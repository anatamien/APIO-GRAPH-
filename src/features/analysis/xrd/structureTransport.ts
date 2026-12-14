/** A v1 offset is relative to the reviewed CIF, never an absolute atom property. */
export type StructureFitParameter = { site: number; bounds: [number, number] } & (
    | { kind: 'coordinate'; direction: number }
    | { kind: 'occupancy-contrast'; from: number; to: number }
    | { kind: 'isotropic-displacement'; occupant: number }
);

export interface StructureFitRequest {
    version: 1;
    cif: string;
    source_sha256: string;
    operation_sha256: string;
    x_deg: number[];
    intensity: number[];
    sigma: number[];
    fixed_background: number[];
    held_out: boolean[];
    geometry: { wavelength_a: number; gaussian_fwhm_deg: number; lorentzian_fwhm_deg: number };
    reflections: { hkl: [number, number, number]; lorentz_polarization: number }[];
    parameters: StructureFitParameter[];
}

const stops = ['gradient', 'step', 'objective', 'iteration-limit', 'stalled', 'fixed'] as const;
type Stop = typeof stops[number];
interface Sensitivity {
    rank: number;
    condition: number | null;
    raw_norms: number[];
    projected_norms: number[];
    retained: number[];
    independent: boolean[];
}

export interface StructureFitReport {
    version: 1;
    method: 'fixed-profile-structure-fit-v1';
    source_sha256: string;
    operation_sha256: string;
    request_sha256: string;
    result: {
        projected_rank: number;
        scale: number;
        train_chi2: number;
        holdout_chi2: number;
        training_points: number;
        held_out_points: number;
        solver_stop: Stop;
        solver_trials: [Stop, Stop, Stop];
        sensitivity: Sensitivity | null;
        sensitivity_stable: boolean;
        profile_evaluations: number;
    } & (
        | { status: 'supported-local'; offsets: number[] }
        | { status: 'not-separated' | 'alternative-minima' | 'active-bound' | 'solver-stopped'; offsets: null }
    );
}

export type FixedAdpStructureFitReport = Omit<StructureFitReport, 'method'> & {
    method: 'fixed-profile-structure-fit-adp-v1';
    fixed_anisotropic_count: number;
};

export interface CatalogBoundStructureFitRequest {
    fit: StructureFitRequest;
    catalog: { min_two_theta_deg: number; max_two_theta_deg: number; catalog_sha256: string };
}

export type CatalogBoundStructureFitReport = Omit<FixedAdpStructureFitReport, 'method'> & {
    method: 'fixed-profile-structure-fit-adp-catalog-v1';
    catalog_sha256: string;
};

const digest = (v: unknown) => typeof v === 'string' && /^[a-f0-9]{64}$/.test(v);
const nonnegative = (n: number) => Number.isFinite(n) && n >= 0;
const index = (n: number) => Number.isSafeInteger(n) && n >= 0;
const decimal = (n: number) => Object.is(n, -0) ? '-0' : String(n);
function badRequest(): never { throw new Error('XRD_STRUCTURE_FIT_REQUEST'); }
function badReport(): never { throw new Error('XRD_STRUCTURE_FIT_RESULT'); }

// Array.every and Array.map skip holes which would otherwise reach JSON as null.
function vector<T>(items: T[], length: number, valid: (item: T, i: number) => boolean): boolean {
    if (!Array.isArray(items) || items.length !== length) return false;
    for (let i = 0; i < length; i++) if (!valid(items[i], i)) return false;
    return true;
}

function checkParameter(p: StructureFitParameter): string {
    if (!p || !index(p.site) || p.site >= 512 || !vector(p.bounds, 2, Number.isFinite)) badRequest();
    // The tagged variants must not carry a second, ambiguous target.
    if (Object.keys(p).length !== (p.kind === 'occupancy-contrast' ? 5 : 4)) badRequest();
    const [lo, hi] = p.bounds;
    if (!Number.isFinite(hi - lo) || hi - lo < 1e-4) badRequest();
    switch (p.kind) {
        case 'coordinate':
            if (!index(p.direction) || p.direction >= 3 || lo < -.2 || hi > .2) badRequest();
            return `coordinate:${p.site}:${p.direction}`;
        case 'occupancy-contrast':
            if (!index(p.from) || !index(p.to) || p.from === p.to || p.from > 1 || p.to > 1) badRequest();
            return `contrast:${p.site}`;
        case 'isotropic-displacement':
            if (!index(p.occupant)) badRequest();
            return `thermal:${p.site}:${p.occupant}`;
        default: return badRequest();
    }
}

function checkShape(r: StructureFitRequest): number {
    if (!r || r.version !== 1 || !digest(r.source_sha256) || !digest(r.operation_sha256)
        || !Array.isArray(r.x_deg) || !Array.isArray(r.parameters) || !Array.isArray(r.reflections)) badRequest();
    const n = r.x_deg.length, m = r.reflections.length, p = r.parameters.length;
    if (n < 10 || n > 200000 || m < 1 || m > 65536 || n * m > 8000000 || p < 1 || p > 3
        || [r.intensity, r.sigma, r.fixed_background, r.held_out].some(a => !Array.isArray(a) || a.length !== n)
        || new Set(Array.from(r.parameters, checkParameter)).size !== p) badRequest();
    let held = 0;
    for (const flag of r.held_out) {
        if (typeof flag !== 'boolean') badRequest();
        if (flag) held++;
    }
    if (held < 2 || n - held < 8 || r.held_out[0] || r.held_out[n - 1]) badRequest();
    return held;
}

/** Preserve f64 round trips through both JSON hops. CIF parsing, model-specific
 * limits and the two content hashes are verified by the native worker. */
export function wireStructureFitRequest(r: StructureFitRequest) {
    checkShape(r);
    const g = r.geometry;
    if (typeof r.cif !== 'string' || !r.cif.length || r.cif.length > 131072
        || new TextEncoder().encode(r.cif).length > 131072 || !g
        || !Number.isFinite(g.wavelength_a) || g.wavelength_a < .1 || g.wavelength_a > 5
        || !nonnegative(g.gaussian_fwhm_deg) || !nonnegative(g.lorentzian_fwhm_deg)
        || !(g.gaussian_fwhm_deg || g.lorentzian_fwhm_deg)) badRequest();
    for (let i = 0; i < r.x_deg.length; i++) {
        const x = r.x_deg[i];
        if (!nonnegative(x) || x >= 180 || (i > 0 && x <= r.x_deg[i - 1])
            || !Number.isFinite(r.intensity[i]) || !nonnegative(r.fixed_background[i])
            || !Number.isFinite(r.sigma[i]) || r.sigma[i] <= 0) badRequest();
    }
    const seen = new Set<string>();
    const reflections = Array.from(r.reflections, ref => {
        if (!ref || !vector(ref.hkl, 3, n => Number.isInteger(n) && Math.abs(n) <= 160)
            || !Number.isFinite(ref.lorentz_polarization) || ref.lorentz_polarization <= 0) badRequest();
        const key = ref.hkl.join(',');
        if (key === '0,0,0' || seen.has(key)) badRequest();
        seen.add(key);
        return { hkl: [...ref.hkl], lorentz_polarization: decimal(ref.lorentz_polarization) };
    });
    return { action: 'fit-structure-v1' as const, request: {
        version: r.version, cif: r.cif, source_sha256: r.source_sha256, operation_sha256: r.operation_sha256,
        x_deg: r.x_deg.map(decimal), intensity: r.intensity.map(decimal), sigma: r.sigma.map(decimal),
        fixed_background: r.fixed_background.map(decimal), held_out: [...r.held_out],
        geometry: {
            wavelength_a: decimal(g.wavelength_a), gaussian_fwhm_deg: decimal(g.gaussian_fwhm_deg),
            lorentzian_fwhm_deg: decimal(g.lorentzian_fwhm_deg),
        },
        reflections, parameters: r.parameters.map(p => ({ ...p, bounds: p.bounds.map(decimal) })),
    } };
}

export function wireFixedAdpStructureFitRequest(request: StructureFitRequest) {
    return { action: 'fit-structure-fixed-adp-v1' as const, request: wireStructureFitRequest(request).request };
}

export function wireCatalogBoundStructureFitRequest(request: CatalogBoundStructureFitRequest) {
    const fit = wireStructureFitRequest(request.fit).request;
    const c = request.catalog;
    if (!c || !digest(c.catalog_sha256) || !(0 <= c.min_two_theta_deg &&
        c.min_two_theta_deg < c.max_two_theta_deg && c.max_two_theta_deg < 180) ||
        !request.fit.x_deg.every(x => c.min_two_theta_deg < x && x < c.max_two_theta_deg)) badRequest();
    return { action: 'fit-structure-fixed-adp-catalog-v1' as const, request: {
        fit,
        catalog: { min_two_theta_deg: decimal(c.min_two_theta_deg),
            max_two_theta_deg: decimal(c.max_two_theta_deg), catalog_sha256: c.catalog_sha256 },
    } };
}

function checkSensitivity(result: StructureFitReport['result'], p: number) {
    const s = result.sensitivity, rank = result.projected_rank;
    if (s === null) {
        if (result.scale !== 0 || rank !== 0 || result.sensitivity_stable || result.status !== 'not-separated') badReport();
        return;
    }
    if (!s || result.scale === 0 || s.rank !== rank || !vector(s.raw_norms, p, nonnegative)
        || !vector(s.projected_norms, p, nonnegative) || !vector(s.retained, p, x => nonnegative(x) && x <= 1)
        || !vector(s.independent, p, x => typeof x === 'boolean')) badReport();
    if (rank === p) {
        if (s.condition === null || !Number.isFinite(s.condition) || s.condition < 1 || !s.independent.every(Boolean)) badReport();
    } else if (s.condition !== null || (rank === 0 && s.independent.some(Boolean))) badReport();
    for (let i = 0; i < p; i++) {
        const raw = s.raw_norms[i], projected = s.projected_norms[i];
        const fraction = raw > 0 ? Math.min(1, projected / raw) : 0;
        if (Math.abs(s.retained[i] - fraction) > 1e-10) badReport();
    }

    // Necessary conditions only. Full rank alone does not establish support.
    if (result.status !== 'not-separated' && (!result.sensitivity_stable || rank !== p
        || s.condition === null || s.condition > 1e6 || Math.max(...s.projected_norms) < s.condition
        || s.projected_norms.some(norm => norm < 1))) badReport();
}

/** Check model identity and observable invariants, not scientific validity.
 * request_sha256 is the worker's canonical Rust serialization, not JS JSON. */
function checkFit(value: unknown, request: StructureFitRequest, fixedAdp: boolean, catalogSha?: string) {
    const held = checkShape(request), p = request.parameters.length;
    const r = value as StructureFitReport | FixedAdpStructureFitReport | CatalogBoundStructureFitReport;
    if (!r || r.version !== 1
        || r.source_sha256 !== request.source_sha256 || r.operation_sha256 !== request.operation_sha256
        || !digest(r.request_sha256)) badReport();
    if (catalogSha !== undefined) {
        if (r.method !== 'fixed-profile-structure-fit-adp-catalog-v1' || !digest(catalogSha)
            || r.catalog_sha256 !== catalogSha || !index(r.fixed_anisotropic_count)
            || r.fixed_anisotropic_count < 1 || r.fixed_anisotropic_count > 512) badReport();
    } else if ('catalog_sha256' in r) badReport();
    else if (fixedAdp) {
        if (r.method !== 'fixed-profile-structure-fit-adp-v1' || !index(r.fixed_anisotropic_count)
            || r.fixed_anisotropic_count < 1 || r.fixed_anisotropic_count > 512) badReport();
    } else if (r.method !== 'fixed-profile-structure-fit-v1' || 'fixed_anisotropic_count' in r) badReport();
    const s = r.result;
    if (!s || s.training_points !== request.x_deg.length - held || s.held_out_points !== held
        || !index(s.projected_rank) || s.projected_rank > p || !nonnegative(s.scale)
        || !nonnegative(s.train_chi2) || !nonnegative(s.holdout_chi2)
        || !index(s.profile_evaluations) || s.profile_evaluations < 1 || s.profile_evaluations > 180
        || s.profile_evaluations * request.x_deg.length * request.reflections.length > 320000000
        || !vector(s.solver_trials, 3, stop => stops.includes(stop)) || !s.solver_trials.includes(s.solver_stop)
        || typeof s.sensitivity_stable !== 'boolean') badReport();
    checkSensitivity(s, p);
    const usable = s.solver_stop === 'gradient' || s.solver_stop === 'step' || s.solver_stop === 'objective';
    if (s.status === 'supported-local') {
        if (!usable || !vector(s.offsets, p, (x, i) => {
            const [lo, hi] = request.parameters[i].bounds;
            return Number.isFinite(x) && x > lo && x < hi;
        })) badReport();
    } else if (s.offsets !== null || !['not-separated', 'alternative-minima', 'active-bound', 'solver-stopped'].includes(s.status)
        || (s.status === 'solver-stopped' && usable)) badReport();
}

export function assertStructureFitReport(value: unknown, request: StructureFitRequest): asserts value is StructureFitReport {
    checkFit(value, request, false);
}

export function assertFixedAdpStructureFitReport(value: unknown, request: StructureFitRequest): asserts value is FixedAdpStructureFitReport {
    checkFit(value, request, true);
}

export function assertCatalogBoundStructureFitReport(
    value: unknown, request: CatalogBoundStructureFitRequest,
): asserts value is CatalogBoundStructureFitReport {
    if (!request.catalog || !digest(request.catalog.catalog_sha256)) badReport();
    checkFit(value, request.fit, true, request.catalog.catalog_sha256);
}