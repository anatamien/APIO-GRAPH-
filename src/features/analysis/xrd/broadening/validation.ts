import type { BroadeningRequest, BroadeningResult, NonnegativeEstimate, SizeEstimate } from './types';

const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);
const positive = (n: unknown) => finite(n) && n > 0;
const digest = (s: unknown) => typeof s === 'string' && /^[a-f0-9]{64}$/.test(s);
const near = (a: number, b: number) => finite(a) && finite(b)
    && Math.abs(a - b) <= 1e-10 * Math.max(Math.abs(a), Math.abs(b));
const pair = (a: number[]) => Array.isArray(a) && a.length === 2;
const interior = (v: number, bounds: number[]) => positive(v) && pair(bounds)
    && positive(bounds[0]) && positive(bounds[1]) && bounds[0] <= v && v <= bounds[1];

function validEstimate(v: NonnegativeEstimate): boolean {
    if (!v || typeof v !== 'object') return false;
    // A one-sided bound must not carry a second, apparently measured point value.
    if (v.kind === 'upper-only') return Object.keys(v).length === 2 && positive(v.upper95_nominal);
    return v.kind === 'interior' && Object.keys(v).length === 3 && interior(v.value, v.interval95);
}

function validSize(size: SizeEstimate, inverse: NonnegativeEstimate): boolean {
    if (!size || typeof size !== 'object' || !validEstimate(inverse)) return false;
    if (size.kind === 'lower-only') {
        return Object.keys(size).length === 2 && positive(size.lower95_nominal)
            && inverse.kind === 'upper-only' && near(size.lower95_nominal, 1 / inverse.upper95_nominal);
    }
    return size.kind === 'interior' && Object.keys(size).length === 3 && interior(size.angstrom, size.interval95)
        && inverse.kind === 'interior' && near(size.angstrom, 1 / inverse.value)
        && near(size.interval95[0], 1 / inverse.interval95[1]) && near(size.interval95[1], 1 / inverse.interval95[0]);
}

function covariance(a: number[][], n: number, allowZero = false): boolean {
    if (!Array.isArray(a) || a.length !== n) return false;
    for (let i = 0; i < n; i++) {
        const row = a[i];
        if (!Array.isArray(row) || row.length !== n) return false;
        if (!finite(row[i]) || (allowZero ? row[i] < 0 : row[i] <= 0)) return false;
        for (let j = 0; j < i; j++) {
            const scale = Math.sqrt(row[i]) * Math.sqrt(a[j][j]);
            if (!finite(row[j]) || !finite(a[j][i]) || Math.abs(row[j] - a[j][i]) > 1e-9 * scale
                || Math.abs(row[j]) > (1 + 1e-9) * scale) return false;
        }
    }
    return true;
}

function fail(): never { throw new Error('XRD_BROADENING_RESULT'); }

/** Check the native ABI and bind row identities to the request, without refitting in JS. */
export function assertBroadeningResult(value: unknown, request: Pick<BroadeningRequest, "peaks" | "held_out" | "phase_id" | "calibration_source_sha256">): asserts value is BroadeningResult {
    const r = value as BroadeningResult;
    const n = request.peaks.length, h = request.held_out.length;
    if (n < 5 || n > 512 || h < 2 || n - h < 3 || new Set(request.held_out).size !== h
        || !r || r.version !== 1 || r.engine_version !== 'apio-xrd-broadening-1' || r.method !== 'lorentzian-size-strain-v1'
        || r.phase_id !== request.phase_id || typeof r.phase_id !== 'string' || !r.phase_id.trim()
        || new TextEncoder().encode(r.phase_id).length > 128 || !digest(r.source_sha256)
        || !digest(r.calibration_source_sha256) || r.calibration_source_sha256 !== request.calibration_source_sha256
        || !Array.isArray(r.peaks) || r.peaks.length !== n || !Array.isArray(r.held_out) || r.held_out.length !== h
        || !Array.isArray(r.held_residual_deg) || r.held_residual_deg.length !== h || !Array.isArray(r.notes)
        || r.notes.length > 64 || r.notes.some(note => typeof note !== 'string' || note.length > 4096)) fail();

    if (!validSize(r.size, r.inverse_size_per_a) || !validEstimate(r.strain)
        || !finite(r.scaled_condition) || r.scaled_condition < 1 || r.scaled_condition >= 1e4
        || !finite(r.training_chi_square) || r.training_chi_square < 0 || r.training_degrees_of_freedom !== n - h - 2
        || !finite(r.max_held_z) || r.max_held_z < 0 || r.max_held_z > 3
        || !covariance(r.conditional_covariance, 2) || !covariance(r.calibration_covariance_deg2, n, true)
        || !covariance(r.total_covariance_deg2, n) || !covariance(r.held_covariance_deg2, h)) fail();

    for (let i = 0; i < n; i++) {
        const p = r.peaks[i], expected = request.peaks[i];
        if (!p || !finite(p.center_deg) || p.center_deg !== expected.center_deg || !pair(p.range_deg)
            || !finite(p.range_deg[0]) || !finite(p.range_deg[1]) || p.range_deg[0] !== expected.range_deg[0]
            || p.range_deg[1] !== expected.range_deg[1] || !positive(p.lorentz_fwhm_deg)
            || !positive(p.conditional_variance_deg2) || !finite(p.d_lorentz_d_gaussian_square)
            || !positive(p.area) || !finite(p.background) || !positive(p.voigt_fwhm_deg)
            || !finite(p.reduced_chi_square) || p.reduced_chi_square < 0) fail();
        for (let j = 0; j <= i; j++) {
            const shared = r.calibration_covariance_deg2[i][j];
            if (!near(r.total_covariance_deg2[i][j], shared + (i === j ? p.conditional_variance_deg2 : 0))) fail();
        }
    }
    let maxZ = 0;
    for (let i = 0; i < h; i++) {
        const index = r.held_out[i], residual = r.held_residual_deg[i];
        if (!Number.isInteger(index) || index <= 0 || index >= n - 1 || index !== request.held_out[i] || !finite(residual)) fail();
        maxZ = Math.max(maxZ, Math.abs(residual) / Math.sqrt(r.held_covariance_deg2[i][i]));
    }
    if (!near(r.max_held_z, maxZ)) fail();
}
