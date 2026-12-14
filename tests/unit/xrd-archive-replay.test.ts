import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { XrdClient } from '../../src/features/analysis/xrd/client';
import { readArchiveReplay, type ArchiveReplayRequest } from '../../src/features/analysis/xrd/rmrsln/replayTransport';

const req: ArchiveReplayRequest = { archiveSha256: 'a'.repeat(64), branch: '0/1/7', bytes: new Uint8Array([5]) };
const grid = [5, 6, 7], reference = [0, 2, 1];
function result() {
    return {
        version: 1, method: 'archived-signed-eq17-obs-doublet-t0-v1',
        archive_sha256: req.archiveSha256, branch_id: req.branch, request_sha256: 'b'.repeat(64),
        x_deg: [...grid], archived_peaks: [...reference], projected: [-1, 2, 1], points: 3, rows: 4,
        negative_eta_rows: 1, out_of_domain_eta_rows: 1, zero_area_rows: 0,
        outside_grid_rows: 1, negative_points: 1, negative_line_terms: 2,
        weighted_rel_pct: 12.5, max_abs_error: 1, max_point_index: 0,
    };
}
describe('bounded archive replay receipt', () => {
    it('keeps negative ordinates and compares the exact selected archive curves', () => {
        const input = result();
        expect(readArchiveReplay(input, req, grid, reference)).toEqual(input);
    });
    it('rejects a stale branch, archive hash, x grid and reference ordinates', () => {
        for (const change of [
            { branch_id: '0/1/8' }, { archive_sha256: 'c'.repeat(64) },
            { x_deg: [5, 6, 7.000000000000001] }, { archived_peaks: [0, 1, 1] }, { request_sha256: '' },
        ]) expect(() => readArchiveReplay({ ...result(), ...change }, req, grid, reference)).toThrow('RMRS_REPLAY_RESULT');
    });
    it('rejects nonfinite, sparse, out-of-bounds or inconsistent diagnostics', () => {
        const sparse = [...grid]; delete sparse[1];
        for (const change of [
            { projected: [Number.NaN, 2, 1] }, { projected: [-1, 2] }, { x_deg: sparse },
            { points: 4 }, { outside_grid_rows: 5 }, { negative_points: 0 }, { weighted_rel_pct: -1 },
            { max_point_index: 3 }, { negative_line_terms: 25 }, { version: 2 },
        ]) expect(() => readArchiveReplay({ ...result(), ...change }, req, grid, reference)).toThrow('RMRS_REPLAY_RESULT');
    });
});
const native = vi.hoisted(() => ({ isTauri: vi.fn(), invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => native);

beforeEach(() => {
    native.isTauri.mockReturnValue(true);
    vi.stubGlobal('Worker', class {
        onmessage?: (event: { data: { result: unknown } }) => void;
        postMessage({ bytes, fit }: { bytes: ArrayBuffer; fit: boolean }) {
            expect(fit).toBe(false);
            const result = JSON.parse(new TextDecoder().decode(bytes));
            queueMicrotask(() => this.onmessage?.({ data: { result } }));
        }
        terminate() {}
    });
});
afterEach(() => { vi.unstubAllGlobals(); vi.resetAllMocks(); });

it('uses a separate binary command with the selected hash and branch, then releases the job', async () => {
    const expected = result();
    native.invoke.mockImplementation(async (name: string) => {
        if (name === 'xrd_start_archive_preview_v1' || name === 'xrd_cancel') return;
        if (name === 'xrd_poll') return { status: 'done', stage: 'done', error: null };
        if (name === 'xrd_result') return new TextEncoder().encode(JSON.stringify(expected)).buffer;
        throw new Error(name);
    });
    expect(await new XrdClient().run({ action:'rmrsln-preview-v1', request:req })).toEqual(expected);
    const calls = native.invoke.mock.calls;
    expect(calls.map(c => c[0])).toEqual(['xrd_start_archive_preview_v1', 'xrd_poll', 'xrd_result', 'xrd_cancel']);
    const requestId = calls[0][2].headers['x-apio-request'];
    expect(calls[0]).toEqual(['xrd_start_archive_preview_v1', req.bytes, { headers: {
        'x-apio-request': requestId, 'x-apio-branch': req.branch, 'x-apio-archive-sha256': req.archiveSha256,
    } }]);
    expect(calls.slice(1).map(c => c[1])).toEqual([{ requestId }, { requestId }, { requestId }]);
});

it('does not consume a late result after cancellation during the archive job', async () => {
    let finish!: (value: unknown) => void;
    const pending = new Promise(resolve => { finish = resolve; });
    native.invoke.mockImplementation(async (name: string) => {
        if (name === 'xrd_start_archive_preview_v1' || name === 'xrd_cancel') return;
        if (name === 'xrd_poll') return pending;
        throw new Error(name);
    });
    const client = new XrdClient();
    const done = client.run({ action: 'rmrsln-preview-v1', request: req });
    const rejected = expect(done).rejects.toHaveProperty('name', 'AbortError');
    await vi.waitFor(() => expect(native.invoke.mock.calls.some(c => c[0] === 'xrd_poll')).toBe(true));
    client.cancel();
    finish({ status: 'done', stage: 'done', error: null });
    await rejected;
    expect(native.invoke.mock.calls.map(c => c[0])).toEqual(['xrd_start_archive_preview_v1', 'xrd_poll', 'xrd_cancel']);
});
