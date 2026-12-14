import { invoke } from '@tauri-apps/api/core';
import {assertJointStructureReport,wireJointStructureRequest,type JointStructureRequest} from './jointStructureTransport';
import {
    assertStructureFitReport, wireStructureFitRequest,
    type StructureFitReport, type StructureFitRequest,
} from './structureTransport';

export const CIF_COPY_ACTION = 'export-structure-fit-cif-v1';
export const JOINT_CIF_COPY_ACTION = 'export-joint-structure-cif-v1';

export interface StructureCifCopyReceipt {
    readonly source_sha256: string;
    readonly fit_request_sha256: string;
    readonly output_sha256: string;
}

/** Snapshot before the first await. Reuse the decimal worker wire, not a
 * JS hash of it. Neither estimates nor a destination are part of the RPC. */
export function wireStructureCifCopy(request: StructureFitRequest, report: StructureFitReport) {
    const fit = wireStructureFitRequest(request).request;
    assertStructureFitReport(report, request);
    if (report.result.status !== 'supported-local') throw new Error('XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT');
    if (fit.parameters.some(p => p.kind === 'isotropic-displacement' || p.site !== fit.parameters[0].site)) {
        throw new Error('XRD_STRUCTURE_EXPORT_UNSUPPORTED');
    }
    return {
        action: CIF_COPY_ACTION,
        request: { version: 1, fit, fit_request_sha256: report.request_sha256 },
    } as const;
}

export function wireJointStructureCifCopy(request:JointStructureRequest,report:unknown,phase:0|1) {
    const fit=wireJointStructureRequest(request).request;
    assertJointStructureReport(report,request);
    if(phase!==0&&phase!==1)throw new Error('XRD_JOINT_STRUCTURE_PHASE');
    if(report.result.status!=='supported-local')throw new Error('XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT');
    return {action:JOINT_CIF_COPY_ACTION,request:{version:1,fit,phase,fit_request_sha256:report.request_sha256}} as const;
}

export type StructureCifCopyJob = ReturnType<typeof wireStructureCifCopy> | ReturnType<typeof wireJointStructureCifCopy>;

/** The native broker verifies the output digest against its owned CIF bytes.
 * Success here is a receipt only; cancellation of the dialog returns null. */
function readStructureCifReceipt(value: unknown, job: StructureCifCopyJob): StructureCifCopyReceipt | null {
    if (value === null) return null;
    const r = value as StructureCifCopyReceipt;
    const source=job.action===JOINT_CIF_COPY_ACTION?job.request.fit.phases[job.request.phase].source_sha256:job.request.fit.source_sha256;
    if (!r || typeof r !== 'object' || Array.isArray(r) || Object.keys(r).length !== 3
        || !['source_sha256', 'fit_request_sha256', 'output_sha256'].every(key => Object.hasOwn(r, key))
        || r.source_sha256 !== source
        || r.fit_request_sha256 !== job.request.fit_request_sha256
        || typeof r.output_sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(r.output_sha256)) {
        throw new Error('XRD_CIF_SAVE_INVALID');
    }
    return { source_sha256: r.source_sha256, fit_request_sha256: r.fit_request_sha256, output_sha256: r.output_sha256 };
}

/** Cancellation releases the job even when the OS dialog has not returned.
 * The native ticket checks its original job again after the dialog closes. */
export async function saveLiveStructureCif(job: StructureCifCopyJob, requestId: string, signal: AbortSignal) {
    const value = await new Promise<unknown>((resolve, reject) => {
        const abort = () => reject(new DOMException('Cancelled', 'AbortError'));
        if (signal.aborted) return abort();
        signal.addEventListener('abort', abort, { once: true });
        void invoke<unknown>('xrd_save_cif_copy', {
            requestId, fitRequestSha256: job.request.fit_request_sha256,
        }).then(resolve, reject).finally(() => signal.removeEventListener('abort', abort));
    });
    return readStructureCifReceipt(value, job);
}
