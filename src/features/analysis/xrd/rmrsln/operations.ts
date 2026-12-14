import { fitContent } from '../../../../domain/fitContent';
import { validRmrslnRecord } from './validation';
import { addPairs, type ProjectDocument } from '../../../../domain/model';
import type { RmrslnProject, RmrslnRecord } from './types';
/** Archive views are source snapshots, with no executable calculation recipe. */
export function importRmrsln(project: ProjectDocument, result: RmrslnProject, sourceName: string): {
    project: ProjectDocument;
    sourceId: string;
} {
    const branch = result.selected;
    if (!branch)
        throw new Error('RMRS_BRANCH');
    const m = branch.measurement;
    if (result.version !== 1 || !/^[a-f0-9]{64}$/.test(result.archive_sha256) || m.x.length < 40 || m.x.length > 200000 || m.x.length !== m.y.length || m.sigma && m.sigma.length !== m.x.length || branch.curves.length > 64)
        throw new Error('RMRS_PROFILE');
    let next = project;
    const add = (x: number[], y: number[], name: string, sigma: number[] | null, visible: boolean) => {
        if (!x.length || x.length !== y.length || x.some(v => !Number.isFinite(v)) || y.some(v => !Number.isFinite(v)) || sigma?.some(v => !Number.isFinite(v) || v < 0))
            throw new Error('RMRS_PROFILE');
        next = addPairs(next, x.map((v, i) => ({ x: v, y: y[i], ...(sigma ? { errorY: sigma[i] } : {}) })), name, { kind: 'import', displayName: `${sourceName} · ${branch.id}` });
        const dataset = next.datasets.at(-1)!;
        next = { ...next, series: next.series.map(s => s.datasetId === dataset.id ? { ...s, visible, includeInAutoRange: visible, errorBars: { x: false, y: false, capSizePt: 3, widthPt: .8, color: s.style.stroke } } : s) };
        return dataset.id;
    };
    const sourceId = add(m.x, m.y, branch.name, m.sigma, true), curveDatasetIds = branch.curves.map(c => ({ id: add(c.x, c.y, `${branch.name} · ${c.path}`, null, false), path: c.path }));
    const record: RmrslnRecord = { version: 1, archiveSHA256: result.archive_sha256, sourceName, branchId: branch.id, branchName: branch.name, measurementDatasetId: sourceId, curveDatasetIds, pointCount: m.x.length, sigmaStored: !!m.sigma, processed: m.processed, xUnit: m.x_unit, yUnit: m.y_unit, settings: branch.settings, report: branch.report };
    const units = { ...next.extensions.datasetUnits as Record<string, {
            x: string;
            y: string;
        }> }, snapshots = { ...next.extensions.importedSnapshots as Record<string, unknown> };
    for (const c of curveDatasetIds) {
        snapshots[c.id] = { source: 'RMRSln', archiveSHA256: result.archive_sha256, branchId: branch.id, path: c.path };
        units[c.id] = { x: m.x_unit, y: m.y_unit };
    }
    units[sourceId] = { x: m.x_unit, y: m.y_unit };
    next = { ...next, extensions: { ...next.extensions, datasetUnits: units, importedSnapshots: snapshots, rmrslnImports: { ...next.extensions.rmrslnImports as Record<string, RmrslnRecord>, [sourceId]: record }, ...(m.radiation ? { diffractionRadiation: { ...next.extensions.diffractionRadiation as Record<string, unknown>, [sourceId]: m.radiation } } : {}) } };
    if (!project.datasets.length)
        next = { ...next, viewport: fitContent(next, next.page.widthPx, next.page.heightPx) };
    return { project: next, sourceId };
}
const recordIndexes = new WeakMap<object, Map<string, RmrslnRecord>>();
export function rmrslnRecord(project: ProjectDocument, datasetId: string): RmrslnRecord | undefined {
    const records = project.extensions.rmrslnImports;
    if (!records || typeof records !== 'object')
        return;
    let index = recordIndexes.get(records);
    if (!index) {
        index = new Map();
        for (const record of Object.values(records))
            if (validRmrslnRecord(record)) {
                index.set(record.measurementDatasetId, record);
                for (const curve of record.curveDatasetIds)
                    index.set(curve.id, record);
            }
        recordIndexes.set(records, index);
    }
    return index.get(datasetId);
}
