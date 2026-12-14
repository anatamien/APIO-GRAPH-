import type { ProjectDocument } from '../../../../domain/model';
import type { RmrslnRecord } from './types';
const object = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);
const text = (value: unknown) => typeof value === 'string' && value.length <= 4096;
export function validRmrslnRecord(value: unknown): value is RmrslnRecord {
    if (!object(value) || value.version !== 1 || typeof value.archiveSHA256 !== 'string' || !/^[a-f0-9]{64}$/.test(value.archiveSHA256))
        return false;
    if (!['sourceName', 'branchId', 'branchName', 'measurementDatasetId', 'xUnit', 'yUnit'].every(k => text(value[k])) || typeof value.processed !== 'boolean' || typeof value.sigmaStored !== 'boolean' || !Number.isInteger(value.pointCount) || Number(value.pointCount) < 40 || Number(value.pointCount) > 200000)
        return false;
    if (!Array.isArray(value.curveDatasetIds) || value.curveDatasetIds.length > 64 || value.curveDatasetIds.some(c => !object(c) || !text(c.id) || !text(c.path)))
        return false;
    if (!object(value.settings) || Object.keys(value.settings).length > 131072 || Object.entries(value.settings).some(([k, v]) => k.length > 4096 || !text(v)))
        return false;
    return Array.isArray(value.report) && value.report.length <= 256 && value.report.every(r => object(r) && text(r.path) && ['exact', 'archive', 'unsupported'].includes(String(r.status)) && text(r.detail));
}
export function validateRmrslnImports(project: ProjectDocument, previous?: ProjectDocument): string[] {
    const value = project.extensions.rmrslnImports;
    if (value === undefined || previous && value === previous.extensions.rmrslnImports)
        return [];
    if (!object(value) || Object.values(value).some(r => !validRmrslnRecord(r)))
        return ['/extensions/rmrslnImports: RMRS_RECORD'];
    return [];
}
