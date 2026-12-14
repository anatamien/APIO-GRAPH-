import { writeFile } from 'node:fs/promises';
import { expect, it } from 'vitest';
import validate from '../../src/domain/generated/aphValidator.js';
import { addPairs, createProject, id } from '../../src/domain/model';
import { deserialize, serialize } from '../../src/domain/project';
import { readWorkspace, writeWorkspace } from '../../src/features/workspace/archive';
import { applyCalibration } from '../../src/features/analysis/xrd/calibration/operations';
import type { AssignedPeak, BroadeningResult } from '../../src/features/analysis/xrd/broadening/types';
import { calibrationFixture } from '../fixtures/xrdCalibration';
import raw from '../fixtures/broadening-raw-reference.json' with { type: 'json' };

// A portable wire-format fixture, not a second fit of the numerical reference.
function fixture() {
    const f = calibrationFixture();
    const calibrated = applyCalibration(f.project, f.project.series[0].id, f.parameters, f.result, 'Reference');
    const calibration = calibrated.calculations[0];
    const { instrument, conditions, geometry, wavelength } = f.result.request;
    const scan = raw.centers_deg.flatMap((center, i) => raw.offsets_deg.map((offset, j) =>
        ({ x: center + offset, y: raw.profiles[i][j], errorY: raw.sigma })));
    const p = addPairs(calibrated, scan, 'Synthetic sample');
    const peaks: AssignedPeak[] = raw.centers_deg.map(center_deg =>
        ({ center_deg, range_deg: [center_deg - 1, center_deg + 1] }));
    const params = {
        version: 1, calibrationId: calibration.id, calibrationSourceSha256: f.result.source_sha256,
        phaseId: 'synthetic-phase', reviewedIsolated: true, scope: { instrument, conditions, geometry, wavelength },
        zeroBound: .15, peaks, heldOut: raw.holdout_indices.slice(), sigma: { kind: 'dataset' },
        resultName: 'Conditional size', sourceUnits: { x: p.axes.x.unit, y: p.axes.y.unit },
        sourceSeriesIds: [p.series.at(-1)!.id], calculatedAt: new Date().toISOString(),
    };
    const diagonal = (n: number, d: number) => Array.from({ length: n }, (_, i) =>
        Array.from({ length: n }, (_, j) => i === j ? d : 0));
    const report: BroadeningResult = {
        version: 1, engine_version: 'apio-xrd-broadening-1', method: 'lorentzian-size-strain-v1',
        phase_id: params.phaseId, source_sha256: 'a'.repeat(64), calibration_source_sha256: f.result.source_sha256,
        peaks: peaks.map(row => ({ ...row, lorentz_fwhm_deg: .08, conditional_variance_deg2: 1e-6,
            d_lorentz_d_gaussian_square: -1, area: 50, background: 12, voigt_fwhm_deg: .1, reduced_chi_square: 1 })),
        held_out: params.heldOut.slice(),
        size: { kind: 'interior', angstrom: 250, interval95: [200, 1 / .003] },
        inverse_size_per_a: { kind: 'interior', value: .004, interval95: [.003, .005] },
        strain: { kind: 'upper-only', upper95_nominal: .001 },
        conditional_covariance: [[1e-7, 0], [0, 1e-7]],
        calibration_covariance_deg2: diagonal(peaks.length, 1e-6), total_covariance_deg2: diagonal(peaks.length, 2e-6),
        held_covariance_deg2: diagonal(params.heldOut.length, 1e-6), held_residual_deg: params.heldOut.map(() => .001),
        scaled_condition: 10, training_chi_square: 2, training_degrees_of_freedom: peaks.length - params.heldOut.length - 2,
        max_held_z: 1, notes: ['Synthetic serialization test.'],
    };
    const calc = {
        id: id(), kind: 'xrd-broadening', sourceDatasetIds: [p.datasets.at(-1)!.id, calibration.resultDatasetId!],
        resultDatasetId: null, algorithmVersion: 1, status: 'valid', parameters: params,
        summary: { formula: 'conditional-size-strain' }, data: { xrdBroadening: report },
    };
    const document = { ...p, schemaVersion: '1.16.0', calculations: [...p.calculations, calc] };
    return { document, calc, params, report };
}

it('routes APH 1.16 broadening only, with a null result dataset and mandatory valid report', () => {
    const { document, calc } = fixture();
    expect(validate(document)).toBe(true);
    for (const schemaVersion of ['1.15.0', '1.17.0']) expect(validate({ ...document, schemaVersion })).toBe(false);
    const [sample, curve] = calc.sourceDatasetIds;
    for (const edit of [{ algorithmVersion: 2 }, { resultDatasetId: id() }, { sourceDatasetIds: [sample] },
        { sourceDatasetIds: [sample, sample] }, { sourceDatasetIds: [sample, curve, id()] }, { summary: {} },
        { summary: { formula: 'other' } }, { data: undefined }, { data: {} }, { kind: 'xrd-fit' }]) {
        expect(validate({ ...document, calculations: [{ ...calc, ...edit }] })).toBe(false);
    }
    calc.status = 'outdated';
    expect(validate(document)).toBe(true);
    Reflect.deleteProperty(calc, 'data');
    calc.status = 'invalid';
    Object.assign(calc.summary, { errorCode: 'XRD_BROADENING_SCOPE' });
    expect(validate(document)).toBe(true);
    Reflect.deleteProperty(calc.summary, 'formula');
    expect(validate(document)).toBe(false);
});

it('keeps phase, calibration, peak selection and absolute uncertainty unambiguous', () => {
    const { document, params, calc } = fixture();
    const accepts = (change: object) => validate({ ...document, calculations: [{ ...calc, parameters: { ...params, ...change } }] });
    expect(accepts({ sigma: { kind: 'constant', value: .2 } })).toBe(true);
    for (const change of [{ reviewedIsolated: false }, { phaseId: '' }, { calibrationId: 'not-an-id' },
        { calibrationSourceSha256: 'abc' }, { zeroBound: -1 }, { scope: { ...params.scope, wavelength: 0 } },
        { peaks: params.peaks.slice(0, 4) }, { heldOut: [1, 1] }, { heldOut: [0, 2] }, { heldOut: [1] },
        { sigma: { kind: 'constant', value: 0 } }, { sigma: { kind: 'dataset', value: .2 } }, { sigma: { kind: 'missing' } },
        { calibration: {} }]) expect(accepts(change)).toBe(false);
});

it('distinguishes one-sided bounds from measured values and validates the report structure', () => {
    const { document, report, calc } = fixture();
    report.size = { kind: 'lower-only', lower95_nominal: 200 };
    report.inverse_size_per_a = { kind: 'upper-only', upper95_nominal: .005 };
    report.strain = { kind: 'interior', value: .002, interval95: [.001, .003] };
    expect(validate(document)).toBe(true);
    for (const change of [{ engine_version: 'apio-xrd-10' }, { method: 'other' }, { source_sha256: 'A'.repeat(64) },
        { size: { ...report.size, angstrom: 250 } }, { strain: { ...report.strain, interval95: [.001] } },
        { inverse_size_per_a: { kind: 'upper-only', upper95_nominal: 0 } }, { conditional_covariance: [[0]] },
        { held_covariance_deg2: [[1]] }, { total_covariance_deg2: [] }, { training_chi_square: -1 }, { max_held_z: 4 },
        { notes: [7] }, { peaks: report.peaks.map(row => ({ ...row, area: 0 })) }]) {
        const data = { xrdBroadening: { ...report, ...change } };
        expect(validate({ ...document, calculations: [{ ...calc, data }] })).toBe(false);
    }
});

it('preserves a calibrated scalar and both ordered sources across APH and an inactive portable workspace tab', async () => {
    const { document, calc } = fixture();
    const project = deserialize(JSON.stringify(document)).project;
    expect(deserialize(serialize(project)).project.calculations.at(-1)).toEqual(calc);
    const tab = id(), active = id();
    const first = await readWorkspace(await writeWorkspace({ id: id(), activeId: tab, tabs: [{ id: tab, label: 'Sample', project }] }));
    const bytes = await writeWorkspace({ id: id(), activeId: active, tabs: [
        { id: active, label: 'Previous', project: { ...createProject(), schemaVersion: '1.15.0' } },
        { packet: first.packet(tab) },
    ] });
    const mixed = await readWorkspace(bytes);
    expect(mixed.manifest.required).toEqual(expect.arrayContaining(['graph-1.15', 'graph-1.16']));
    const restored = mixed.graph(tab);
    expect(restored.calculations.at(-1)).toEqual(calc);
    expect(restored.datasets).toEqual(project.datasets);
    if (process.env.APIO_BROADENING_WORKSPACE_FIXTURE) await writeFile(process.env.APIO_BROADENING_WORKSPACE_FIXTURE, bytes);
});
