
import { expect, it } from 'vitest';
import {
    assertFixedAdpStructureInspectReport, assertStructureInspectReport, wireStructureInspectRequest,
} from '../../src/features/analysis/xrd/structureInspectTransport';

const source_sha256 = '1'.repeat(64), operation_sha256 = '2'.repeat(64);
const input = { version: 1 as const, cif: 'data_reviewed\n' };
const report = () => ({
    version: 1, engine_version: 'apio-xrd-1',
    source_sha256, operation_sha256, operation_tag: '_space_group_symop_operation_xyz',
    operation_count: 2, declared_names: { number: 2, hermann_mauguin: 'P -1', hall: null },
    cell: { lengths_a: [5, 6, 7], angles_deg: [90, 90, 90] }, expanded_atom_count: 3,
    sites: [
        { index: 0, label: 'C1', fractional: [0, 0, 0], multiplicity: 1,
            occupants: [{ index: 0, label: 'C1', element: 'C', occupancy: 1, b_iso_a2: 0.1, oxidation: 0 }],
            fractional_basis: [], stabilizer_count: 2, motion_refusal: null },
        { index: 1, label: 'O1', fractional: [.12, .23, .37], multiplicity: 2,
            occupants: [{ index: 0, label: 'O1', element: 'O', occupancy: .8, b_iso_a2: 1, oxidation: 0 }],
            fractional_basis: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], stabilizer_count: 1, motion_refusal: null },
    ],
    limits: { max_cif_bytes: 131072, max_tokens: 4096, max_operations: 192, max_sites: 512, max_expanded_atoms: 4096, max_report_bytes: 1048576 },
    diagnostic_codes: [], notes: [],
});

it('limits and transparently transports explicit CIF inspection', () => {
    expect(wireStructureInspectRequest(input)).toEqual({ action: 'inspect-structure-v1', request: input });
    expect(() => wireStructureInspectRequest({ ...input, cif: ' '.repeat(131073) })).toThrow();
});

it('checks exact source identity, dimensions and stabilizer provenance', () => {
    expect(() => assertStructureInspectReport(report(), source_sha256)).not.toThrow();
    for (const changes of [
        { source_sha256: '3'.repeat(64) }, { operation_sha256: 'bad' },
        { expanded_atom_count: 5 }, { operation_count: 3 }, { sites: report().sites.slice(1) },
        { cell: { lengths_a: [0, 6, 7], angles_deg: [90, 90, 90] } },
    ]) expect(() => assertStructureInspectReport({ ...report(), ...changes }, source_sha256)).toThrow();
});

it('distinguishes fixed coordinates from a refusal to build a basis', () => {
    const r = report(), first = r.sites[0];
    const refused = { ...first, fractional_basis: null, stabilizer_count: null, motion_refusal: 'XRD_STRUCTURE_SITE_BASIS' };
    expect(() => assertStructureInspectReport({ ...r, sites: [refused, r.sites[1]] }, source_sha256)).not.toThrow();
    expect(() => assertStructureInspectReport({ ...r, sites: [{ ...refused, motion_refusal: null }, r.sites[1]] }, source_sha256)).toThrow();
});

it('counts fixed asymmetric occupants rather than expanded atoms and forbids scalar masquerades', () => {
    const r = report(), [a, b] = r.sites;
    const scalar = { ...a.occupants[0], fixed_anisotropic: false };
    const tensor = { ...b.occupants[0], fixed_anisotropic: true, b_iso_a2: null };
    const fixed = {
        ...r, method: 'fixed-adp-structure-inspection-v1', fixed_anisotropic_count: 1,
        notes: ['XRD_STRUCTURE_FIXED_ANISOTROPIC'],
        sites: [{ ...a, occupants: [scalar] }, { ...b, occupants: [tensor] }],
    };
    expect(() => assertFixedAdpStructureInspectReport(fixed, source_sha256)).not.toThrow();
    expect(() => assertStructureInspectReport(fixed, source_sha256)).toThrow();
    expect(() => assertStructureInspectReport({ ...r, fixed_anisotropic_count: 1 }, source_sha256)).toThrow();
    expect(() => assertStructureInspectReport({ ...r, sites: [a, { ...b, occupants: [
        { ...b.occupants[0], fixed_anisotropic: true },
    ] }] }, source_sha256)).toThrow();
    for (const patch of [
        { method: undefined }, { method: 'fixed-profile-structure-fit-adp-v1' }, { notes: [] },
        { notes: [...fixed.notes, 'XRD_STRUCTURE_ISOTROPIC_ONLY'] },
        { source_sha256: '0'.repeat(64) }, { fixed_anisotropic_count: 2 }, { fixed_anisotropic_count: 0 },
        { sites: [a, fixed.sites[1]] }, { sites: [{ ...a, occupants: [{ ...scalar, b_iso_a2: null }] }, fixed.sites[1]] },
        { sites: [fixed.sites[0], { ...b, occupants: [tensor, { ...scalar, label: 'N', occupancy: .1, index: 1 }] }] },
        ...[{ fixed_anisotropic: 1 }, { b_iso_a2: 0 }, { b_iso_a2: undefined }, { label: scalar.label }].map(p =>
            ({ sites: [fixed.sites[0], { ...b, occupants: [{ ...tensor, ...p }] }] })),
    ]) expect(() => assertFixedAdpStructureInspectReport({ ...fixed, ...patch }, source_sha256))
        .toThrow('XRD_STRUCTURE_INSPECT_RESULT');
});
