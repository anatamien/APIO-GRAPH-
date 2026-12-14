import { execFileSync } from 'node:child_process';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import raw from '../fixtures/broadening-raw-reference.json' with { type: 'json' };
import standards from '../fixtures/calibration-profile-references.json' with { type: 'json' };
import type { CalibrationRequest } from '../../src/features/analysis/xrd/calibration/types';
import type { BroadeningRequest, BroadeningResult } from '../../src/features/analysis/xrd/broadening/types';
import { assertBroadeningResult } from '../../src/features/analysis/xrd/broadening/validation';
import { XrdClient } from '../../src/features/analysis/xrd/client';

const native = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => native);

function request(): BroadeningRequest {
    const standard = standards.known_sigma_squared_width_case;
    const calibration: CalibrationRequest = {
        version: 1, squared_input: true, geometry: 'bragg-brentano-symmetric', wavelength: 1.5406,
        standard: 'Synthetic independent standard', reference_source: 'SciPy reference fixture',
        instrument: 'Fixture', conditions: 'Independent stable settings', specimen_assumption: 'specified', tolerance: .05,
        reference: standard.reference_coefficients_deg2 as CalibrationRequest['reference'],
        observations: [...standard.rows].sort((a, b) => a.angle_deg - b.angle_deg)
            .map(({ id, angle_deg, value, sigma }) => ({ id, angle: angle_deg, value, sigma })),
        holdout_ids: standard.rows.filter(row => row.holdout).map(row => row.id),
    };
    const x_deg = raw.centers_deg.flatMap(c => raw.offsets_deg.map(offset => c + offset));
    return {
        version: 1, x_deg, intensity: raw.profiles.flat(), sigma: x_deg.map(() => raw.sigma),
        peaks: raw.centers_deg.map(center_deg => ({ center_deg, range_deg: [center_deg - 1, center_deg + 1] })),
        held_out: [...raw.holdout_indices], phase_id: 'synthetic-phase', reviewed_isolated: true,
        geometry: calibration.geometry, instrument: calibration.instrument, conditions: calibration.conditions,
        wavelengths_a: [calibration.wavelength], zero_bound_deg: .15, calibration_source_sha256: raw.source_sha256, calibration,
    };
}

function report(r: BroadeningRequest): BroadeningResult {
    const diagonal = (n: number, value: number) => Array.from({ length: n }, (_, j) =>
        Array.from({ length: n }, (_, i) => i === j ? value : 0));
    return {
        version: 1, engine_version: 'apio-xrd-broadening-1', method: 'lorentzian-size-strain-v1',
        phase_id: r.phase_id, source_sha256: 'a'.repeat(64), calibration_source_sha256: r.calibration_source_sha256,
        peaks: r.peaks.map(p => ({ center_deg: p.center_deg, range_deg: [...p.range_deg], lorentz_fwhm_deg: .08,
            conditional_variance_deg2: 1e-6, d_lorentz_d_gaussian_square: -1,
            area: 50, background: 12, voigt_fwhm_deg: .1, reduced_chi_square: 1 })),
        held_out: [...r.held_out], size: { kind: 'interior', angstrom: 250, interval95: [200, 1 / .003] },
        inverse_size_per_a: { kind: 'interior', value: .004, interval95: [.003, .005] },
        strain: { kind: 'upper-only', upper95_nominal: .001 },
        conditional_covariance: [[1e-7, 0], [0, 1e-7]],
        calibration_covariance_deg2: diagonal(r.peaks.length, 1e-6),
        total_covariance_deg2: diagonal(r.peaks.length, 2e-6),
        held_covariance_deg2: diagonal(r.held_out.length, 1e-6),
        held_residual_deg: r.held_out.map(() => .001),
        scaled_condition: 10, training_chi_square: 2, training_degrees_of_freedom: r.peaks.length - r.held_out.length - 2,
        max_held_z: 1, notes: ['Synthetic result for transport tests.'],
    };
}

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

function broker(run: (wire: unknown) => unknown) {
    let reply: unknown;
    native.invoke.mockImplementation(async (command: string, args: { request?: unknown }) => {
        if (command === 'xrd_start') reply = run(args.request);
        if (command === 'xrd_poll') return { status: 'done', stage: 'fit', error: null };
        if (command === 'xrd_result') return new TextEncoder().encode(JSON.stringify(reply)).buffer;
    });
}
const estimate = (r: BroadeningRequest) => new XrdClient().run({ action: 'estimate-broadening-v1', request: r });

it('sends exact observation, window, radiation and calibration decimals without changing held-out indices', async () => {
    const r = request();
    r.intensity[0] = -0;
    r.sigma[2] = .8000000000000002;
    const original = structuredClone(r);
    const result = report(r);
    broker(wire => {
        const c = r.calibration;
        expect(wire).toMatchObject({ action: 'estimate-broadening-v1', request: {
            version: 1, held_out: r.held_out, x_deg: r.x_deg.map(String), sigma: r.sigma.map(String),
            intensity: r.intensity.map(v => Object.is(v, -0) ? '-0' : String(v)),
            peaks: r.peaks.map(p => ({ center_deg: String(p.center_deg), range_deg: p.range_deg.map(String) })),
            wavelengths_a: ['1.5406'], zero_bound_deg: '0.15',
            calibration: { ...c, wavelength: '1.5406', tolerance: '0.05', reference: c.reference.map(String),
                observations: c.observations.map(o => ({ id: o.id, angle: String(o.angle), value: String(o.value), sigma: String(o.sigma) })) },
        } });
        return result;
    });
    expect(await estimate(r)).toEqual(result);
    expect(r).toEqual(original);
});

it('preserves nominal one-sided bounds, rejecting contradictory point estimates', () => {
    const r = request(), data = report(r);
    data.size = { kind: 'lower-only', lower95_nominal: 500 };
    data.inverse_size_per_a = { kind: 'upper-only', upper95_nominal: .002 };
    data.strain = { kind: 'interior', value: .0005, interval95: [.0003, .0007] };
    expect(() => assertBroadeningResult(data, r)).not.toThrow();
    for (const size of [{ ...data.size, angstrom: 500 }, { kind: 'lower-only', lower95_nominal: -1 }, { kind: 'interior', angstrom: 500, interval95: [200, 800] }]) {
        expect(() => assertBroadeningResult({ ...data, size }, r)).toThrow('XRD_BROADENING_RESULT');
    }
});

it('rejects invalid metadata, diagnostics, covariance shapes and nonfinite fields', () => {
    const r = request(), data = report(r);
    for (const invalid of [
        null, { version: 2 }, { engine_version: 'apio-xrd-9' }, { method: 'unverified' }, { phase_id: 'another' },
        { source_sha256: 'bad' }, { calibration_source_sha256: '0'.repeat(64) }, { held_out: [...r.held_out].reverse() },
        { peaks: [] }, { conditional_covariance: [[1, 0]] }, { total_covariance_deg2: [] }, { held_covariance_deg2: [[]] },
        { held_residual_deg: [1, 2] }, { scaled_condition: Infinity }, { training_degrees_of_freedom: 100 },
        { training_chi_square: NaN }, { max_held_z: 4 }, { notes: [7] },
        { strain: { kind: 'upper-only', upper95_nominal: 0 } }, { strain: { kind: 'interior', value: .2, interval95: [.3, .1] } },
    ]) expect(() => assertBroadeningResult(invalid && { ...data, ...invalid }, r)).toThrow('XRD_BROADENING_RESULT');
    data.calibration_covariance_deg2[1][2] = NaN;
    expect(() => assertBroadeningResult(data, r)).toThrow('XRD_BROADENING_RESULT');
});

it('does not send nonfinite decimal strings or an oversized raw request', async () => {
    const input = request();
    input.sigma[2] = Infinity;
    await expect(estimate(input)).rejects.toThrow('XRD_BROADENING_NUMERIC');
    const invalid = request();
    invalid.calibration.observations[0].angle = NaN;
    await expect(estimate(invalid)).rejects.toThrow('XRD_BROADENING_NUMERIC');
    await expect(estimate({ ...request(), x_deg: new Array(200001) })).rejects.toThrow('XRD_BROADENING_OBSERVATIONS');
    expect(native.invoke).not.toHaveBeenCalledWith('xrd_start', expect.anything());
});

it('rejects changed peak identity at the client boundary before returning a report', async () => {
    const r = request(), stale = report(r);
    stale.peaks[0].range_deg[0] += .02;
    broker(() => stale);
    await expect(estimate(r)).rejects.toThrow('XRD_BROADENING_RESULT');
    expect(native.invoke).toHaveBeenLastCalledWith('xrd_cancel', expect.anything());
});

it('respects native availability and cancellation while the broker is running', async () => {
    native.isTauri.mockReturnValueOnce(false);
    await expect(estimate(request())).rejects.toThrow('XRD_NATIVE_REQUIRED');
    expect(native.invoke).not.toHaveBeenCalled();
    native.invoke.mockImplementation(async command => command === 'xrd_poll' ? { status: 'running', stage: 'fit' } : undefined);
    const client = new XrdClient();
    const pending = client.run({ action: 'estimate-broadening-v1', request: request() });
    const check = expect(pending).rejects.toMatchObject({ name: 'AbortError' });
    await vi.waitFor(() => expect(native.invoke).toHaveBeenCalledWith('xrd_poll', expect.anything()));
    client.cancel();
    await check;
});

const worker = process.env.APIO_XRD_WORKER_EXE;
it.runIf(worker)('round-trips the synthetic raw reference through the native worker ABI', async () => {
    broker(wire => {
        const output = execFileSync(worker!, [], { input: JSON.stringify(wire), encoding: 'utf8', windowsHide: true, timeout: 15000 });
        const line = output.split(/\r?\n/).find(s => s.startsWith('R'));
        if (!line) throw new Error('Missing native result');
        return JSON.parse(line.slice(1));
    });
    const q = request();
    const calibration = await new XrdClient().run({ action: 'calibrate-widths', request: q.calibration });
    q.calibration_source_sha256 = calibration.source_sha256;
    const result = await estimate(q);
    expect(result.size.kind).toBe('interior');
    expect(result.strain.kind).toBe('interior');
    if (result.size.kind === 'interior') expect(result.size.angstrom).toBeCloseTo(raw.expected_size_a, 1);
    if (result.strain.kind === 'interior') expect(result.strain.value).toBeCloseTo(raw.expected_strain, 6);
}, 20000);
