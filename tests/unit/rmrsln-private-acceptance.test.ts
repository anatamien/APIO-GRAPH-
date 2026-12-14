import { rmrsCellOption } from '../../src/features/analysis/xrd/rmrsln/cell';
import { changeXrdMethod } from '../../src/features/analysis/xrd/decompositionMode';
import { xrdRequest } from '../../src/features/analysis/xrd/operations';
import { initialXrdSettings, type XrdResult } from '../../src/features/analysis/xrd/types';

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import { expect, it } from 'vitest';
import { createProject } from '../../src/domain/model';
import { deserialize, serialize } from '../../src/domain/project';
import { importRmrsln, rmrslnRecord } from '../../src/features/analysis/xrd/rmrsln/operations';
import { planRmrslnRecipe } from '../../src/features/analysis/xrd/rmrsln/recipe';
import type { RmrslnProject } from '../../src/features/analysis/xrd/rmrsln/types';

const worker = process.env.APIO_XRD_WORKER_EXE;
const file = process.env.APIO_RIGAKU_RECIPE_FIXTURE;
const branch = process.env.APIO_RIGAKU_RECIPE_BRANCH;

it.skipIf(!(worker && file && branch))('keeps the real Rigaku measurement exact and copies all five discrete lines into a reviewable draft', () => {
    const id = Buffer.from(branch!, 'utf8');
    const header = Buffer.alloc(8);
    header.write('APRM');
    header.writeUInt32LE(id.length, 4);
    const output = execFileSync(worker!, ['--apio-xrd-worker'], { input: Buffer.concat([header, id, readFileSync(file!)]), maxBuffer: 96 * 1024 * 1024, timeout: 30000, windowsHide: true });
    expect(output[0]).toBe(82); // Rust worker R frame.
    const decoded = JSON.parse(output.subarray(1).toString('utf8')) as RmrslnProject;
    const measurement = decoded.selected!.measurement;
    const imported = importRmrsln(createProject(), decoded, basename(file!));
    const reopened = deserialize(serialize(imported.project)).project;
    const dataset = reopened.datasets.find(candidate => candidate.id === imported.sourceId)!;
    const record = rmrslnRecord(reopened, imported.sourceId)!;
    const draft = planRmrslnRecipe(reopened, record);
    expect(decoded.selected!.id).toBe(branch);
    expect(dataset.points.map(point => point.x)).toEqual(measurement.x);
    expect(dataset.points.map(point => point.y)).toEqual(measurement.y);
    expect(dataset.points.map(point => point.errorY)).toEqual(measurement.sigma);
    expect(reopened.calculations).toHaveLength(0);
    expect(draft.status).toBe('review');
    expect(draft.issues).toContain('spectrumApproximation');
    const lines = draft.settings?.radiation_lines;
    expect(lines).toHaveLength(5);
    expect(lines).toEqual(Array.from({ length: 5 }, (_, i) => ({
        wavelength_a: Number(record.settings[`PDInstrumentModel/EmissionArray[0]/Emission[${i}]/Wavelength[0]`]),
        relative_intensity: Number(record.settings[`PDInstrumentModel/EmissionArray[0]/Emission[${i}]/Ratio[0]/Value[0]`]),
    })));
    expect(draft.settings?.min_angle).toBe(measurement.x[0]);
    expect(draft.settings?.max_angle).toBe(measurement.x.at(-1));
    expect(draft.settings?.wavelength).toBeUndefined();
    expect(draft.weightMode).toBe('uncertainty');
    const vendor = decoded.selected!;
    const signal = vendor.curves.find(curve => curve.path === 'WPPF/Profile')!;
    const background = vendor.curves.find(curve => curve.path === 'WPPF/Background')!;
    expect(signal.x).toEqual(measurement.x);
    expect(background.x).toEqual(measurement.x);
    let residual = 0, observed = 0;
    for (let i = 0; i < measurement.x.length; i++) {
        const sigma = measurement.sigma![i];
        residual += ((measurement.y[i] - signal.y[i] - background.y[i]) / sigma) ** 2;
        observed += (measurement.y[i] / sigma) ** 2;
    }
    const archivedRwp = Number(vendor.settings['WPPF/Rwp[0]']);
    expect(archivedRwp).toBeGreaterThan(0);
    expect(Math.sqrt(residual / observed)).toBeCloseTo(archivedRwp, 12);

});


const sourceCif = process.env.APIO_RIGAKU_CELL_CIF;
it.skipIf(!(worker && file && branch && sourceCif))('fits the real Ni scan with each reviewed cell without modifying its CIF', () => {
    const id = Buffer.from(branch!, 'utf8');
    const header = Buffer.alloc(8);
    header.write('APRM');
    header.writeUInt32LE(id.length, 4);
    const run = (input: Buffer) => {
        const output = execFileSync(worker!, ['--apio-xrd-worker'], { input, maxBuffer: 96 * 1024 * 1024, timeout: 30000, windowsHide: true });
        const result = output.toString('utf8').split(/\r?\n/).find(line => line.startsWith('R'));
        expect(result).toBeDefined();
        return JSON.parse(result!.slice(1));
    };
    const archive = run(Buffer.concat([header, id, readFileSync(file!)])) as RmrslnProject;
    const { project, sourceId } = importRmrsln(createProject(), archive, basename(file!));
    const record = rmrslnRecord(project, sourceId)!;
    const original = readFileSync(sourceCif!);
    const cif = { id: 'phase', name: basename(sourceCif!, '.cif'), text: original.toString('utf8') };
    const option = rmrsCellOption(record, cif)!;
    expect(option.selected).toBe('original');
    expect(rmrsCellOption(record, option.refined)?.original).toEqual(cif);
    const plan = planRmrslnRecipe(project, record);
    const radiation_lines = plan.settings?.radiation_lines;
    const settings = { ...initialXrdSettings(), wavelength: radiation_lines![0].wavelength_a, radiation_lines, ratio: 0, min_angle: 10, max_angle: 35 };
    const fit = (phase: typeof cif) => {
        const params = changeXrdMethod({ phases: [phase], settings, weightMode: plan.weightMode }, 'pawley');
        const q = xrdRequest(project, 'dataset:' + sourceId, params);
        const result = run(Buffer.from(JSON.stringify(q))) as XrdResult;
        expect(result.decomposition?.stop).toBe('converged');
        return result;
    };
    const first = fit(option.original), second = fit(option.refined);
    expect(second.observed).toEqual(first.observed);
    expect(first.decomposition?.phases[0].cell.a).toBe(13.4);
    expect(second.decomposition?.phases[0].cell.a).toBeCloseTo(14.27505, 5);
    expect(first.rwp_pct).toBeCloseTo(1.15804, 4);
    expect(second.rwp_pct).toBeCloseTo(0.62364, 4);
    expect(readFileSync(sourceCif!)).toEqual(original);
});
