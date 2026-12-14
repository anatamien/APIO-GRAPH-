import { describe, it, expect } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { translate } from '../../src/app/i18n';
import { RmrslnReport } from '../../src/features/analysis/xrd/rmrsln/Report';
import { createProject } from '../../src/domain/model';
import { deserialize, serialize, validateProject } from '../../src/domain/project';
import { importRmrsln, rmrslnRecord } from '../../src/features/analysis/xrd/rmrsln/operations';
import { rmrslnFixture } from '../fixtures/rmrsln';
import { xrdRequest } from '../../src/features/analysis/xrd/operations';
import { initialXrdSettings } from '../../src/features/analysis/xrd/types';
describe('RMRSln archive import', () => {
    it.each(['ru', 'en'] as const)('shows localized nominal grid warnings in the existing transfer report (%s)', language => {
        const f = rmrslnFixture();
        const header = 'MeasuredProfile/DataHeader/ScanInformation/';
        const notes = [
            { path: header + 'Range', detail: 'rmrs.headerRangeInfo', status: 'archive' },
            { path: header + 'Step', detail: 'rmrs.headerStepInfo', status: 'archive' },
        ] as const;
        f.selected!.report.push(...notes);
        const { project, sourceId } = importRmrsln(createProject(), f, 'Synthetic.rmrsln');
        const reopened = deserialize(serialize(project)).project;
        const record = rmrslnRecord(reopened, sourceId)!;
        expect(record.report.slice(-2)).toEqual(notes);
        const t = translate(language);
        const html = renderToStaticMarkup(createElement(RmrslnReport, { record, t })).split('<details')[0];
        for (const { detail } of notes) {
            expect(t(detail)).not.toBe(detail);
            expect(html).toContain(t(detail));
        }
    });
    it('retains actual coordinates and sigma, marks saved views and roundtrips without a calculation', () => {
        const p = createProject(), f = rmrslnFixture();
        f.selected!.measurement.x[1] = 9.9;
        const result = importRmrsln(p, f, 'Synthetic.rmrsln'), q = result.project;
        expect(p.datasets).toHaveLength(0);
        expect(q.calculations).toHaveLength(0);
        expect(q.datasets).toHaveLength(2);
        expect(q.viewport.xMax).toBeGreaterThan(13.9);
        expect(q.datasets[0].points[1].x).toBe(9.9);
        expect(q.datasets[0].points[0].errorY).toBe(1.2345678901234567);
        expect(q.series[1].visible).toBe(false);
        expect(q.extensions.diffractionRadiation).toBeUndefined();
        expect(validateProject(q).errors).toEqual([]);
        const reopened = deserialize(serialize(q)).project;
        expect(reopened.datasets).toEqual(q.datasets);
        expect(rmrslnRecord(reopened, q.datasets[1].id)?.archiveSHA256).toBe('a'.repeat(64));
    });
    it('rejects malformed provenance and corrupted source values atomically', () => {
        const p = createProject(), f = rmrslnFixture();
        f.selected!.measurement.y[1] = NaN;
        expect(() => importRmrsln(p, f, 'Synthetic.rmrsln')).toThrow('RMRS_PROFILE');
        expect(p.datasets).toHaveLength(0);
        const q = importRmrsln(p, rmrslnFixture(), 'Synthetic.rmrsln').project;
        (q.extensions.rmrslnImports as Record<string, unknown>)[q.datasets[0].id] = { version: 1, report: 'not a report' };
        expect(validateProject(q).errors.some(e => e.includes('RMRS_RECORD'))).toBe(true);
    });
    it('does not feed archived Rigaku fit curves back as measured input', () => {
        const { project, sourceId } = importRmrsln(createProject(), rmrslnFixture(), 'Synthetic.rmrsln');
        const parameters = { phases: [], settings: initialXrdSettings(), weightMode: 'counting' as const };
        expect(xrdRequest(project, `dataset:${sourceId}`, parameters).request.y[0]).toBe(100);
        expect(() => xrdRequest(project, `dataset:${project.datasets[1].id}`, parameters)).toThrow('RMRS_ARCHIVE_NOT_MEASUREMENT');
    });
    it('reuses immutable import lookup during navigation', () => {
        const q = importRmrsln(createProject(), rmrslnFixture(), 'Synthetic.rmrsln').project;
        const record = Object.values(q.extensions.rmrslnImports as Record<string, {
            settings: Record<string, string>;
        }>)[0];
        let reads = 0;
        Object.defineProperty(record.settings, 'probe', { enumerable: true, get: () => { reads++; return 'retained'; } });
        rmrslnRecord(q, q.datasets[0].id);
        const once = reads;
        rmrslnRecord({ ...q, viewport: { ...q.viewport, xMin: -1 } }, q.datasets[1].id);
        expect(reads).toBe(once);
    });
});
