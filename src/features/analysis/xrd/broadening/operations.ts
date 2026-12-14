import type { Calculation, Dataset, ProjectDocument } from '../../../../domain/model';
import { id, schemaAtLeast } from '../../../../domain/model';
import { dependencyIndex, datasetUnits, dependentCalculations } from '../../../../domain/dependencies';
import { calibrationRequest } from '../calibration/request';
import { calibrationScopeMatches } from '../calibration/link';
import { assertCalibrationResult, sameRequest } from '../calibration/validation';
import type { CalibrationParameters, CalibrationScope } from '../calibration/types';
import type { RmrslnRecord } from '../rmrsln/types';
import type { ImportedXrdScan } from '../types';
import type { XrdClient } from '../client';
import { assertBroadeningResult } from './validation';
import type { AssignedPeak, BroadeningRequest, BroadeningResult } from './types';

export interface BroadeningParameters {
    version: 1;
    calibrationId: string;
    calibrationSourceSha256: string;
    phaseId: string;
    reviewedIsolated: true;
    scope: CalibrationScope;
    zeroBound: number;
    peaks: AssignedPeak[];
    heldOut: number[];
    sigma: { kind: 'dataset' } | { kind: 'constant'; value: number };
}

const fail = (code: string): never => { throw new Error('XRD_BROADENING_' + code); };
const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);

function requestIdentity(p: BroadeningParameters) {
    return { peaks: p.peaks, held_out: p.heldOut, phase_id: p.phaseId, calibration_source_sha256: p.calibrationSourceSha256 };
}

function checkRecipe(p: BroadeningParameters) {
    if (p.version !== 1 || p.reviewedIsolated !== true ||
        typeof p.phaseId !== 'string' || !p.phaseId.trim() || new TextEncoder().encode(p.phaseId).length > 128 ||
        typeof p.calibrationId !== 'string' || !p.calibrationId ||
        typeof p.calibrationSourceSha256 !== 'string' || !/^[a-f0-9]{64}$/.test(p.calibrationSourceSha256) ||
        !finite(p.zeroBound) || p.zeroBound < 0 || p.zeroBound > 1 ||
        !p.sigma || !['dataset', 'constant'].includes(p.sigma.kind) ||
        p.sigma.kind === 'constant' && (!finite(p.sigma.value) || p.sigma.value <= 0)) fail('RECIPE');
    const n = p.peaks?.length;
    if (!Array.isArray(p.peaks) || n < 5 || n > 512 || !Array.isArray(p.heldOut) ||
        p.heldOut.length < 2 || n - p.heldOut.length < 3 || new Set(p.heldOut).size !== p.heldOut.length ||
        p.heldOut.some(i => !Number.isInteger(i) || i < 1 || i >= n-1)) fail('WINDOWS');
    let previous = -Infinity;
    for (const q of p.peaks) {
        if (!q || !finite(q.center_deg) || !Array.isArray(q.range_deg) || q.range_deg.length !== 2) fail('WINDOWS');
        const [lo, hi] = q.range_deg;
        if (!finite(lo) || !finite(hi) || lo < 0 || hi > 170 || !(lo < q.center_deg && q.center_deg < hi) || !(lo > previous)) fail('WINDOWS');
        previous = hi;
    }
}

function eligibleCalibration(record: Calculation | undefined, p: BroadeningParameters) {
    const r = record?.data?.xrdCalibration;
    if (!record || record.kind !== 'xrd-calibration' || record.status !== 'valid' || !record.resultDatasetId || !r ||
        !r.validation.passed || !r.validation.within_range || r.rank !== 3 || !r.covariance ||
        r.covariance_model === 'residual-estimate' || r.source_sha256 !== p.calibrationSourceSha256 ||
        !calibrationScopeMatches(p.scope, r.request)) return fail('CALIBRATION_STALE');
    const lo = Math.max(0, p.peaks[0].range_deg[0] - 10 - p.zeroBound);
    const hi = Math.min(2 * Math.asin(.999) * 180 / Math.PI, p.peaks.at(-1)!.range_deg[1] + 10 + p.zeroBound);
    if (lo < r.range[0] || hi > r.range[1]) fail('EXTRAPOLATION');
    return { id: record.id, datasetId: record.resultDatasetId, inputId: record.sourceDatasetIds[0], result: r, parameters: record.parameters };
}

function context(project: ProjectDocument, sourceId: string, p: BroadeningParameters) {
    checkRecipe(p);
    const i = dependencyIndex(project);
    const series = project.series.find(s => s.id === sourceId);
    const raw = i.datasets.get(series?.datasetId ?? sourceId.replace(/^dataset:/, ''));
    const calibration = eligibleCalibration(i.calculations.get(p.calibrationId), p);
    if (!raw || raw.role !== 'raw' || raw.id === calibration.inputId || raw.id === calibration.datasetId)
        return fail('SOURCE');
    const imported = (project.extensions.rmrslnImports as Record<string, RmrslnRecord> | undefined)?.[raw.id];
    const radiation = (project.extensions.diffractionRadiation as Record<string, ImportedXrdScan['radiation']> | undefined)?.[raw.id];
    if (imported?.processed || dependentCalculations(i,[raw.id]).has(calibration.id)) fail('SOURCE');
    if (imported && !radiation) fail('SINGLE_LINE');
    if (radiation && (radiation.wavelengths_a.length !== 1 || radiation.wavelengths_a[0] !== p.scope.wavelength))
        fail('SINGLE_LINE');
    if (p.sigma.kind === 'dataset' && imported && !imported.sigmaStored) fail('OBSERVATIONS');
    return { raw, calibration, series };
}

function leftBoundary(d: Dataset, x: number, inclusive: boolean): number {
    let a = 0, b = d.points.length;
    while (a < b) {
        const at = Math.floor((a+b)/2);
        if (d.points[at].x < x || inclusive && d.points[at].x === x) a = at+1;
        else b = at;
    }
    return a;
}

export function broadeningRequest(project: ProjectDocument, sourceId: string, p: BroadeningParameters): {action: 'estimate-broadening-v1';request: BroadeningRequest} {
    const {raw, calibration} = context(project, sourceId, p);
    if (raw.points.length < 41 || raw.points.length > 200000) fail('OBSERVATIONS');
    const x_deg: number[] = [], intensity: number[] = [], sigma: number[] = [];
    let last = -Infinity;
    for (const point of raw.points) {
        const u = raw.uncertainty?.y;
        const sd = p.sigma.kind === 'constant' ? p.sigma.value
            : u?.mode === 'constant' ? u.value : u?.mode !== 'none' ? point.errorY : undefined;
        if (!finite(point.x) || point.x < 0 || point.x > 170 || point.x <= last || !finite(point.y) || !finite(sd) || sd <= 0)
            return fail('OBSERVATIONS');
        x_deg.push(point.x); intensity.push(point.y); sigma.push(sd);
        last = point.x;
    }
    for (const q of p.peaks) {
        const [a,b] = q.range_deg, count = leftBoundary(raw,b,true) - leftBoundary(raw,a,false);
        if (a < x_deg[0] || b > last || count < 41 || count > 8192) fail('WINDOWS');
    }
    assertCalibrationResult(calibration.result);
    const current = calibrationRequest(project, 'dataset:'+calibration.inputId, calibration.parameters as unknown as CalibrationParameters).request;
    if (!sameRequest(current, calibration.result.request)) fail('CALIBRATION_STALE');
    const {wavelength,...scope} = p.scope;
    return {action:'estimate-broadening-v1', request:{
        version:1,x_deg,intensity,sigma,...structuredClone(requestIdentity(p)),reviewed_isolated:true,
        ...scope,wavelengths_a:[wavelength],zero_bound_deg:p.zeroBound,calibration:current,
    }};
}

export async function runBroadening(project: ProjectDocument,sourceId: string,p: BroadeningParameters,client: XrdClient,progress?: (stage: string) => void): Promise<BroadeningResult> {
    return client.run(broadeningRequest(project,sourceId,p),progress);
}

/** Store a scalar report only, never create or modify a diffraction curve. */
export function applyBroadening(project: ProjectDocument,sourceId: string,p: BroadeningParameters,result: BroadeningResult,editingId?: string): ProjectDocument {
    const {raw,calibration,series} = context(project,sourceId,p);
    assertBroadeningResult(result,requestIdentity(p));
    const previous = editingId === undefined ? undefined : project.calculations.find(c=>c.id===editingId);
    if (editingId!==undefined && (!previous || previous.kind!=='xrd-broadening' || previous.sourceDatasetIds[0]!==raw.id)) fail('SOURCE');
    const record: Calculation = {
        id: previous?.id ?? id(),kind:'xrd-broadening',algorithmVersion:1,status:'valid',
        sourceDatasetIds:[raw.id,calibration.datasetId],resultDatasetId:null,
        parameters:{...structuredClone(p),sourceUnits:datasetUnits(project,raw.id),sourceSeriesIds:series?[series.id]:[],
            ...(previous?.parameters.resultName?{resultName:previous.parameters.resultName}:{}),calculatedAt:new Date().toISOString()},
        summary:{formula:'conditional-size-strain',n:result.peaks.length},
        data:{xrdBroadening:result},
    };
    return {...project,schemaVersion:schemaAtLeast(project.schemaVersion,'1.16.0'),
        calculations:previous?project.calculations.map(c=>c.id===previous.id?record:c):[...project.calculations,record]};
}

export function validateBroadeningCalculation(c: Calculation, calculations: Map<string, Calculation>, datasets: Map<string, Dataset>, previous?: Calculation): string[] {
    if (c.kind!=='xrd-broadening') return c.data?.xrdBroadening?['XRD_BROADENING_OWNER']:[];
    try {
        const p = c.parameters as unknown as BroadeningParameters;
        if (c.parameters!==previous?.parameters) checkRecipe(p);
        const cal=calculations.get(p.calibrationId),raw=datasets.get(c.sourceDatasetIds[0]),r=c.data?.xrdBroadening;
        if (c.algorithmVersion!==1 || c.resultDatasetId!==null || c.sourceDatasetIds.length!==2 ||
            !raw || raw.role!=='raw'||!cal||cal.kind!=='xrd-calibration'||cal.resultDatasetId!==c.sourceDatasetIds[1]||
            raw.id===cal.sourceDatasetIds[0] || c.summary.formula!=='conditional-size-strain') fail('SOURCE');
        if (c.status==='valid') {eligibleCalibration(cal,p);if(!r) fail('RESULT')}
        if (r && (r!==previous?.data?.xrdBroadening || c.parameters!==previous?.parameters)) assertBroadeningResult(r,requestIdentity(p));
        return [];
    } catch (e) {
        return ['/calculations/'+c.id+': '+(e instanceof Error?e.message:'XRD_BROADENING_RESULT')];
    }
}
