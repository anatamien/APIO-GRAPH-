
export type StructureInspectRequest = { version: 1; cif: string };

type Triple = [number, number, number];
type Occupant = { index: number; label: string; element: string; occupancy: number; b_iso_a2: number; oxidation: number };
type FixedAdpOccupant = Omit<Occupant, 'b_iso_a2'> & (
    | { fixed_anisotropic: true; b_iso_a2: null }
    | { fixed_anisotropic: false; b_iso_a2: number }
);
type InspectedSite<T = Occupant> = {
    index: number;
    label: string;
    fractional: Triple;
    multiplicity: number;
    occupants: T[];
    fractional_basis: Triple[] | null;
    stabilizer_count: number | null;
    motion_refusal: string | null;
};
type Limits = {
    max_cif_bytes: number;
    max_tokens: number;
    max_operations: number;
    max_sites: number;
    max_expanded_atoms: number;
    max_report_bytes: number;
};
export type StructureInspectReport = {
    version: 1;
    engine_version: 'apio-xrd-1';
    source_sha256: string;
    operation_sha256: string;
    operation_tag: string;
    operation_count: number;
    declared_names: { number: number | null; hermann_mauguin: string | null; hall: string | null };
    cell: { lengths_a: Triple; angles_deg: Triple };
    expanded_atom_count: number;
    sites: InspectedSite[];
    limits: Limits;
    diagnostic_codes: string[];
    notes: string[];
};
export type FixedAdpStructureInspectReport = Omit<StructureInspectReport, 'sites'> & {
    method: 'fixed-adp-structure-inspection-v1';
    fixed_anisotropic_count: number;
    sites: InspectedSite<FixedAdpOccupant>[];
};

const MAX_CIF_BYTES = 131072;
const OPS = ['_space_group_symop_operation_xyz', '_symmetry_equiv_pos_as_xyz'];
const sha = (v: unknown) => typeof v === 'string' && /^[a-f0-9]{64}$/.test(v);
const object = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);
const real = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const integer = (v: unknown, min: number, max: number): v is number =>
    real(v) && Number.isInteger(v) && v >= min && v <= max;
const text = (v: unknown): v is string => typeof v === 'string' && v.length > 0 && v.length <= MAX_CIF_BYTES;
const triple = (v: unknown, check: (v: number) => boolean): v is Triple =>
    Array.isArray(v) && v.length === 3 && Array.from(v).every(x => real(x) && check(x));
const texts = (v: unknown): v is string[] => Array.isArray(v) && v.length <= 512 && Array.from(v).every(text);
function assert(ok: unknown): asserts ok {
    if (!ok) throw new Error('XRD_STRUCTURE_INSPECT_RESULT');
}

export function wireStructureInspectRequest(request: StructureInspectRequest) {
    if (request.version !== 1 || !text(request.cif) || new TextEncoder().encode(request.cif).length > MAX_CIF_BYTES) {
        throw new Error('XRD_STRUCTURE_INSPECT_REQUEST');
    }
    return { action: 'inspect-structure-v1' as const, request: { version: 1 as const, cif: request.cif } };
}

export function wireFixedAdpStructureInspectRequest(request: StructureInspectRequest) {
    return { action: 'inspect-structure-fixed-adp-v1' as const, request: wireStructureInspectRequest(request).request };
}

function checkSite(value: unknown, index: number, operations: number, adpLabels: Set<string> | null) {
    assert(object(value) && value.index === index && text(value.label));
    assert(triple(value.fractional, x => x >= 0 && x < 1));
    assert(integer(value.multiplicity, 1, operations) && operations % value.multiplicity === 0);
    assert(Array.isArray(value.occupants) && value.occupants.length > 0 && value.occupants.length <= 512);
    let total = 0, fixed = 0;
    for (const [i, atom] of value.occupants.entries()) {
        assert(object(atom) && atom.index === i && text(atom.label) && text(atom.element));
        assert(real(atom.occupancy) && atom.occupancy > 0 && atom.occupancy <= 1);
        assert(real(atom.oxidation));
        if (adpLabels) {
            assert(typeof atom.fixed_anisotropic === 'boolean' && !adpLabels.has(atom.label));
            adpLabels.add(atom.label);
        } else assert(!('fixed_anisotropic' in atom));
        if (atom.fixed_anisotropic === true) {
            // Tensors belong to single-occupant asymmetric sites, not symmetry copies.
            assert(value.occupants.length === 1 && atom.b_iso_a2 === null);
            fixed++;
        } else assert(real(atom.b_iso_a2) && atom.b_iso_a2 >= 0);
        total += atom.occupancy;
    }
    assert(total <= 1 + 1e-8);
    if (value.fractional_basis === null) {
        assert(value.stabilizer_count === null && text(value.motion_refusal));
    } else {
        assert(Array.isArray(value.fractional_basis) && value.fractional_basis.length <= 3 &&
            Array.from(value.fractional_basis).every(v => triple(v, () => true) && v.some(x => x !== 0)));
        assert(integer(value.stabilizer_count, 1, operations) && value.motion_refusal === null);
        assert(value.stabilizer_count * value.multiplicity === operations);
    }
    return { multiplicity: value.multiplicity, fixed };
}

function checkInspection(value: unknown, sourceSha256: string, fixedAdp: boolean) {
    assert(object(value) && value.version === 1 && value.engine_version === 'apio-xrd-1');
    assert(sha(value.source_sha256) && sourceSha256 === value.source_sha256 && sha(value.operation_sha256));
    assert(text(value.operation_tag) && OPS.includes(value.operation_tag) && integer(value.operation_count, 1, 192));
    assert(object(value.cell) && triple(value.cell.lengths_a, x => x > 0) && triple(value.cell.angles_deg, x => x > 0 && x < 180));
    assert(object(value.declared_names) && (value.declared_names.number === null || integer(value.declared_names.number, 1, 230)));
    assert(value.declared_names.hermann_mauguin === null || text(value.declared_names.hermann_mauguin));
    assert(value.declared_names.hall === null || text(value.declared_names.hall));
    assert(object(value.limits) && value.limits.max_cif_bytes === MAX_CIF_BYTES &&
        value.limits.max_tokens === 4096 && value.limits.max_operations === 192 &&
        value.limits.max_sites === 512 && value.limits.max_expanded_atoms === 4096 &&
        value.limits.max_report_bytes === 1048576);
    assert(integer(value.expanded_atom_count, 1, 4096) && Array.isArray(value.sites));
    assert(value.sites.length > 0 && value.sites.length <= 512 && texts(value.diagnostic_codes) && texts(value.notes));
    const fixedNote = 'XRD_STRUCTURE_FIXED_ANISOTROPIC';
    if (fixedAdp) {
        assert(value.method === 'fixed-adp-structure-inspection-v1' && integer(value.fixed_anisotropic_count, 1, value.sites.length));
        assert(value.notes.includes(fixedNote) && !value.notes.includes('XRD_STRUCTURE_ISOTROPIC_ONLY'));
    } else {
        assert(!('method' in value) && !('fixed_anisotropic_count' in value) && !value.notes.includes(fixedNote));
    }
    const adpLabels = fixedAdp ? new Set<string>() : null;
    let total = 0, count = 0;
    for (const [i, site] of value.sites.entries()) {
        const { multiplicity, fixed } = checkSite(site, i, value.operation_count, adpLabels);
        total += multiplicity;
        count += fixed;
    }
    assert(total === value.expanded_atom_count);
    if (fixedAdp) assert(count === value.fixed_anisotropic_count);
}

export function assertStructureInspectReport(value: unknown, sourceSha256: string): asserts value is StructureInspectReport {
    checkInspection(value, sourceSha256, false);
}

export function assertFixedAdpStructureInspectReport(value: unknown, sourceSha256: string): asserts value is FixedAdpStructureInspectReport {
    checkInspection(value, sourceSha256, true);
}
