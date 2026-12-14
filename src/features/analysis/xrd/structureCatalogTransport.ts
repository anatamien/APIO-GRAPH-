/** The interval selects Bragg centers, not the domain of profile tails. */
export interface StructureCatalogRequest {
    version: 1;
    cif: string;
    source_sha256: string;
    operation_sha256: string;
    min_two_theta_deg: number;
    max_two_theta_deg: number;
    wavelength_a: number;
}

/** Does not certify the physical geometry, estimate intensities, or start a fit. */
export interface StructureCatalogSummary {
    version: 1;
    method: 'signed-bragg-center-catalog-v1';
    source_sha256: string;
    operation_sha256: string;
    catalog_sha256: string;
    min_two_theta_deg: string;
    max_two_theta_deg: string;
    wavelength_a: string;
    signed_center_count: number;
    center_span_deg: [number, number] | null;
}

export type FixedAdpStructureCatalogSummary = Omit<StructureCatalogSummary, 'method'> & {
    method: 'signed-bragg-center-catalog-fixed-adp-v1';
    fixed_anisotropic_count: number;
};

const sha = (v: unknown) => typeof v === 'string' && /^[a-f0-9]{64}$/.test(v);
const decimal = (n: number) => Object.is(n, -0) ? '-0' : String(n);
const real = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const exact = (v: unknown, n: number) =>
    typeof v === 'string' && v.length <= 384 && /^-?\d+(?:\.\d+)?(?:e[+-]?\d+)?$/i.test(v) && Object.is(Number(v), n);
const fields = ['min_two_theta_deg', 'max_two_theta_deg', 'wavelength_a'] as const;

export function wireStructureCatalogRequest(request: StructureCatalogRequest) {
    const { version, cif, source_sha256, operation_sha256, min_two_theta_deg: lo,
        max_two_theta_deg: hi, wavelength_a: wavelength } = request;
    if (version !== 1 || typeof cif !== 'string' || cif.length === 0 || cif.length > 131072
        || new TextEncoder().encode(cif).length > 131072 || !sha(source_sha256) || !sha(operation_sha256)
        || !real(lo) || !real(hi) || !(0 <= lo && lo < hi && hi < 180) || !real(wavelength) || wavelength <= 0) {
        throw new Error('XRD_STRUCTURE_CATALOG_REQUEST');
    }
    return {
        action: 'summarize-structure-catalog-v1' as const,
        request: {
            version, cif, source_sha256, operation_sha256,
            min_two_theta_deg: decimal(lo), max_two_theta_deg: decimal(hi), wavelength_a: decimal(wavelength),
        },
    };
}

export function wireFixedAdpStructureCatalogRequest(request: StructureCatalogRequest) {
    return { action: 'summarize-structure-catalog-fixed-adp-v1' as const, request: wireStructureCatalogRequest(request).request };
}

function requireCatalog(ok: unknown): asserts ok {
    if (!ok) throw new Error('XRD_STRUCTURE_CATALOG_RESULT');
}

function checkSummary(value: unknown, request: StructureCatalogRequest, fixed: boolean) {
    requireCatalog(typeof value === 'object' && value !== null && !Array.isArray(value));
    const r = value as Record<string, unknown>;
    requireCatalog(r.version === 1 && Object.keys(r).length === (fixed ? 11 : 10));
    if (fixed) {
        const tensors = r.fixed_anisotropic_count;
        requireCatalog(r.method === 'signed-bragg-center-catalog-fixed-adp-v1' &&
            real(tensors) && Number.isInteger(tensors) && tensors >= 1 && tensors <= 512);
    } else {
        requireCatalog(r.method === 'signed-bragg-center-catalog-v1');
    }
    requireCatalog(r.source_sha256 === request.source_sha256 && r.operation_sha256 === request.operation_sha256 &&
        sha(r.catalog_sha256) && fields.every(key => exact(r[key], request[key])));
    const count = r.signed_center_count, span = r.center_span_deg;
    requireCatalog(real(count) && count >= 0 && count <= 65536 && count % 2 === 0);
    if (count === 0) {
        requireCatalog(span === null);
    } else {
        requireCatalog(Array.isArray(span) && span.length === 2);
        const [lo, hi]: unknown[] = span;
        requireCatalog(real(lo) && real(hi) && request.min_two_theta_deg < lo && lo <= hi && hi < request.max_two_theta_deg);
    }
}
export function assertStructureCatalogSummary(
    value: unknown, request: StructureCatalogRequest,
): asserts value is StructureCatalogSummary {
    checkSummary(value, request, false);
}

export function assertFixedAdpStructureCatalogSummary(
    value: unknown, request: StructureCatalogRequest,
): asserts value is FixedAdpStructureCatalogSummary {
    checkSummary(value, request, true);
}