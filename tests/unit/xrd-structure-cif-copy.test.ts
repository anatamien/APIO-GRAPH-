import { createHash } from 'node:crypto';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { XrdClient } from '../../src/features/analysis/xrd/client';
import type { StructureFitReport, StructureFitRequest } from '../../src/features/analysis/xrd/structureTransport';
import { initialXrdSettings } from '../../src/features/analysis/xrd/types';

const native = vi.hoisted(() => ({ isTauri: vi.fn(), invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => native);

// Transport fixture only: the worker (not this renderer) authenticates all
// scientific inputs and resolves whether any estimate can be exported.
function sample() {
    const cif = 'data_fixture\r\n';
    const x = Array.from({ length: 12 }, (_, i) => 11 + i / 10);
    const fit: StructureFitRequest = {
        version: 1, cif, source_sha256: createHash('sha256').update(cif).digest('hex'),
        operation_sha256: 'a'.repeat(64), x_deg: x,
        intensity: x.map((v, i) => i ? v : -0), sigma: x.map(() => .4000000000000001),
        fixed_background: x.map(() => 2), held_out: x.map((_, i) => i === 3 || i === 7),
        geometry: { wavelength_a: 1.540593, gaussian_fwhm_deg: .31, lorentzian_fwhm_deg: .06 },
        reflections: [1, 2].map(h => ({ hkl: [h, 0, 0], lorentz_polarization: 1 })),
        parameters: [{ kind: 'coordinate', site: 1, direction: 0, bounds: [-.05, .02] }],
    };
    const report: StructureFitReport = {
        version: 1, method: 'fixed-profile-structure-fit-v1',
        source_sha256: fit.source_sha256, operation_sha256: fit.operation_sha256,
        request_sha256: 'b'.repeat(64),
        result: {
            status: 'supported-local', projected_rank: 1, offsets: [.01], scale: 1, train_chi2: 3, holdout_chi2: 1,
            training_points: 10, held_out_points: 2, solver_stop: 'step',
            solver_trials: ['objective', 'step', 'stalled'], sensitivity_stable: true, profile_evaluations: 80,
            sensitivity: { rank: 1, condition: 1, raw_norms: [5], projected_norms: [4], retained: [.8], independent: [true] },
        },
    };
    const receipt = {
        source_sha256: fit.source_sha256, fit_request_sha256: report.request_sha256, output_sha256: 'c'.repeat(64),
    };
    return { fit, report, receipt };
}

const commands = () => native.invoke.mock.calls.map(([key]) => key);
function broker(save: () => unknown, cancel?: () => unknown) {
    native.invoke.mockImplementation(async (command: string) => {
        if (command === 'xrd_start') return;
        if (command === 'xrd_poll') return { status: 'done', stage: 'done', error: null };
        if (command === 'xrd_save_cif_copy') return save();
        if (command === 'xrd_cancel') return cancel?.();
        throw new Error('Unexpected raw response request');
    });
}
function gate<T>() {
    let finish!: (value: T) => void;
    const wait = new Promise<T>(resolve => { finish = resolve; });
    return { finish, wait };
}
beforeEach(() => native.isTauri.mockReturnValue(true));
afterEach(() => vi.resetAllMocks());

it('holds the live replay for native Save As without consuming or decoding the generated CIF', async () => {
    const { fit, report, receipt } = sample();
    broker(() => receipt);
    const progress = vi.fn();
    const save = new XrdClient().saveStructureCifCopy(fit, report, progress);
    fit.cif = 'swapped';
    fit.intensity[0] = 123;
    fit.parameters[0].bounds[0] = -.02;
    report.request_sha256 = 'f'.repeat(64);
    expect(await save).toEqual(receipt);
    expect(progress).toHaveBeenCalledWith('done');
    expect(commands()).toEqual(['xrd_start', 'xrd_poll', 'xrd_save_cif_copy', 'xrd_cancel']);
    const { requestId, request } = native.invoke.mock.calls[0][1];
    expect(requestId).toBeTruthy();
    expect(request.action).toBe('export-structure-fit-cif-v1');
    expect(request.request).toEqual({
        version: 1, fit_request_sha256: receipt.fit_request_sha256,
        fit: expect.objectContaining({ cif: 'data_fixture\r\n', source_sha256: receipt.source_sha256 }),
    });
    expect(request.request.fit.intensity[0]).toBe('-0');
    expect(request.request.fit.sigma[2]).toBe('0.4000000000000001');
    expect(request.request.fit.parameters[0].bounds).toEqual(['-0.05', '0.02']);
    expect(request.request.fit).not.toHaveProperty('offsets');
    expect(native.invoke.mock.calls.slice(1)).toEqual([
        ['xrd_poll', { requestId }],
        ['xrd_save_cif_copy', { requestId, fitRequestSha256: receipt.fit_request_sha256 }],
        ['xrd_cancel', { requestId }],
    ]);
});

it('does not open a dialog for unreviewed, stale, unsupported or forged estimates', async () => {
    const { fit, report, receipt } = sample();
    broker(() => receipt);
    const client = new XrdClient();
    const refused = { ...report.result, status: 'not-separated' as const, offsets: null };
    await expect(client.saveStructureCifCopy(fit, { ...report, result: refused }))
        .rejects.toThrow('XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT');
    await expect(client.saveStructureCifCopy(fit, { ...report, operation_sha256: '0'.repeat(64) }))
        .rejects.toThrow('XRD_STRUCTURE_FIT_RESULT');
    await expect(client.saveStructureCifCopy(fit, { ...report, result: { ...report.result, sensitivity_stable: false } }))
        .rejects.toThrow('XRD_STRUCTURE_FIT_RESULT');
    await expect(client.saveStructureCifCopy({ ...fit, parameters: [
        { kind: 'isotropic-displacement', site: 1, occupant: 0, bounds: [-.2, .2] },
    ] }, report)).rejects.toThrow('XRD_STRUCTURE_EXPORT_UNSUPPORTED');
    await expect(client.saveStructureCifCopy({ ...fit, cif: fit.cif + ' ' }, report))
        .rejects.toThrow('XRD_STRUCTURE_STALE');
    expect(commands()).not.toContain('xrd_start');
    expect(commands()).not.toContain('xrd_save_cif_copy');
    native.isTauri.mockReturnValue(false);
    await expect(client.saveStructureCifCopy(fit, report)).rejects.toThrow('XRD_NATIVE_REQUIRED');
});

it('keeps the export action out of the byte-consuming generic run route', async () => {
    broker(() => null);
    await expect(new XrdClient().run({ action: 'export-structure-fit-cif-v1' } as never))
        .rejects.toThrow('XRD_CIF_SAVE_REQUIRED');
    expect(native.invoke).not.toHaveBeenCalled();
});

it('distinguishes dialog dismissal from an occupied path and always releases the job', async () => {
    const { fit, report } = sample();
    const client = new XrdClient();
    broker(() => null);
    expect(await client.saveStructureCifCopy(fit, report)).toBeNull();
    broker(() => Promise.reject('FILE_ALREADY_EXISTS'));
    await expect(client.saveStructureCifCopy(fit, report)).rejects.toThrow('FILE_ALREADY_EXISTS');
    expect(commands().filter(c => c === 'xrd_cancel')).toHaveLength(2);
    expect(commands()).not.toContain('xrd_result');
});

it('accepts only native receipt digests bound to the reviewed source and requested fit', async () => {
    const { fit, report, receipt } = sample();
    for (const bad of [undefined, {}, { ...receipt, source_sha256: '0'.repeat(64) },
        { ...receipt, fit_request_sha256: '0'.repeat(64) }, { ...receipt, output_sha256: 'a'.repeat(63) },
        { ...receipt, output_sha256: 'F'.repeat(64) }, { ...receipt, path: 'unexpected.cif' },
        { ...receipt, cif: 'data_unexpected' }]) {
        broker(() => bad);
        await expect(new XrdClient().saveStructureCifCopy(fit, report)).rejects.toThrow('XRD_CIF_SAVE_INVALID');
        expect(commands().at(-1)).toBe('xrd_cancel');
    }
});

it('does not save a changed request rejected by native replay or a job cancelled by its last progress callback', async () => {
    const { fit, report } = sample();
    const client = new XrdClient();
    native.invoke.mockImplementation(async command => command === 'xrd_poll'
        ? { status: 'error', stage: 'starting', error: 'XRD_STRUCTURE_FIT_STALE' } : undefined);
    await expect(client.saveStructureCifCopy(fit, report)).rejects.toThrow('XRD_STRUCTURE_FIT_STALE');
    broker(() => null);
    await expect(client.saveStructureCifCopy(fit, report, () => client.cancel())).rejects.toMatchObject({ name: 'AbortError' });
    expect(commands()).not.toContain('xrd_save_cif_copy');
    expect(commands().filter(c => c === 'xrd_cancel')).toHaveLength(2);
});

it('does not resolve a stale receipt after replacement or release the replacement by mistake', async () => {
    const { fit, report, receipt } = sample();
    const first = gate<typeof receipt>();
    let n = 0;
    broker(() => ++n === 1 ? first.wait : null);
    const client = new XrdClient();
    const stale = client.saveStructureCifCopy(fit, report).catch((e: Error) => e);
    await vi.waitFor(() => expect(n).toBe(1));
    expect(await client.saveStructureCifCopy(fit, report)).toBeNull();
    first.finish(receipt);
    expect(await stale).toMatchObject({ name: 'AbortError' });
    const ids = (cmd: string) => native.invoke.mock.calls.filter(([k]) => k === cmd).map(([, a]) => a.requestId);
    expect(new Set(ids('xrd_start')).size).toBe(2);
    expect(ids('xrd_cancel')).toEqual(ids('xrd_start'));
});

it('cancels the owned session without waiting for a dismissed native dialog to report back', async () => {
    const { fit, report } = sample();
    const dialog = gate<null>();
    broker(() => dialog.wait);
    const client = new XrdClient();
    const settled = vi.fn();
    const saving = client.saveStructureCifCopy(fit, report).then(settled, settled);
    await vi.waitFor(() => expect(commands()).toContain('xrd_save_cif_copy'));
    client.cancel();
    try {
        await vi.waitFor(() => expect(settled).toHaveBeenCalledWith(expect.objectContaining({ name: 'AbortError' })),
            { timeout: 500 });
        expect(commands().at(-1)).toBe('xrd_cancel');
    } finally { dialog.finish(null); await saving; }
    expect(settled).toHaveBeenCalledTimes(1);
});

it('refuses contradictory completion and error before exposing the native save dialog', async () => {
    const { fit, report } = sample();
    native.invoke.mockImplementation(async command => command === 'xrd_poll'
        ? { status: 'done', stage: 'done', error: 'XRD_STRUCTURE_FIT_STALE' } : undefined);
    await expect(new XrdClient().saveStructureCifCopy(fit, report)).rejects.toThrow('XRD_STRUCTURE_FIT_STALE');
    expect(commands()).toEqual(['xrd_start', 'xrd_poll', 'xrd_cancel']);
});

it('shares the pending native release barrier with ordinary operations on other clients', async () => {
    const { fit, report } = sample();
    const release = gate<void>();
    broker(() => null, () => release.wait);
    const saving = new XrdClient().saveStructureCifCopy(fit, report);
    await vi.waitFor(() => expect(commands().at(-1)).toBe('xrd_cancel'));
    const other = new XrdClient();
    const next = other.run({ action: 'parameters', phases: [], settings: initialXrdSettings() }, () => other.cancel())
        .catch((e: Error) => e);
    try {
        await new Promise(resolve => setTimeout(resolve, 20));
        expect(commands().filter(c => c === 'xrd_start')).toHaveLength(1);
    } finally { release.finish(); }
    expect(await saving).toBeNull();
    expect(await next).toMatchObject({ name: 'AbortError' });
    expect(commands().filter(c => c === 'xrd_start')).toHaveLength(2);
    expect(commands()).not.toContain('xrd_result');
});
