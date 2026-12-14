import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { expect, it } from 'vitest';
import {
    assertStructureFitReport, wireStructureFitRequest, assertCatalogBoundStructureFitReport, wireCatalogBoundStructureFitRequest,
    type StructureFitRequest, type StructureFitReport,
} from '../../src/features/analysis/xrd/structureTransport';

function request(): StructureFitRequest {
    const cif = `data_synthetic_mixed
_cell_length_a 8
_cell_length_b 8
_cell_length_c 8
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0 0 0 0.5 0.40
O1 O 0 0 0 0.5 1
C2 C 0.5 0.5 0.5 0.50 0.65
loop_
_space_group_symop_operation_xyz
'x,y,z'
`;
    const x_deg = Array.from({ length: 12 }, (_, i) => 10.5 + .1 * i);
    return {
        version: 1, cif, source_sha256: createHash('sha256').update(cif).digest('hex'),
        operation_sha256: 'bb8869aa0f2c2e6386081119a98a1f7da8277cd56f71e0a1ec06fdbaa0445e19',
        x_deg, intensity: x_deg.map((_, i) => i ? .7 : -0), sigma: x_deg.map(() => .8000000000000002),
        fixed_background: x_deg.map(() => 1.1), held_out: x_deg.map((_, i) => i === 3 || i === 7),
        geometry: { wavelength_a: 1.540593, gaussian_fwhm_deg: .31, lorentzian_fwhm_deg: .06 },
        reflections: [
            { hkl: [1, 0, 0], lorentz_polarization: 1.0000000000000002 },
            { hkl: [-1, 0, 0], lorentz_polarization: 1 },
        ],
        parameters: [
            { kind: 'coordinate', site: 1, direction: 0, bounds: [-.01, .01] },
            { kind: 'occupancy-contrast', site: 0, from: 0, to: 1, bounds: [-.3, .3] },
            { kind: 'isotropic-displacement', site: 0, occupant: 1, bounds: [-.5, 1.5] },
        ],
    };
}

// Mock boundary data, not a numerical solution for the toy profile.
function report(q: StructureFitRequest): StructureFitReport {
    return {
        version: 1, method: 'fixed-profile-structure-fit-v1', source_sha256: q.source_sha256,
        operation_sha256: q.operation_sha256, request_sha256: 'b'.repeat(64),
        result: {
            status: 'supported-local', projected_rank: 3, offsets: [0, -.2, 1.2], scale: 1,
            train_chi2: 12, holdout_chi2: 1, training_points: 10, held_out_points: 2,
            solver_stop: 'step', solver_trials: ['iteration-limit', 'step', 'objective'],
            sensitivity: {
                rank: 3, condition: 4, raw_norms: [10, 5, 2], projected_norms: [8, 4, 2],
                retained: [.8, .8, 1], independent: [true, true, true],
            },
            sensitivity_stable: true, profile_evaluations: 84,
        },
    };
}

it('preserves reviewed CIF, integer identities, ordered parameters, mask and exact floating-point decimals', () => {
    const q = request(), before = structuredClone(q);
    const wire = wireStructureFitRequest(q);
    expect(q).toEqual(before);
    expect(JSON.parse(JSON.stringify(wire))).toEqual({ action: 'fit-structure-v1', request: {
        ...q, x_deg: q.x_deg.map(String), intensity: ['-0', ...q.intensity.slice(1).map(String)],
        sigma: q.sigma.map(String), fixed_background: q.fixed_background.map(String),
        geometry: { wavelength_a: '1.540593', gaussian_fwhm_deg: '0.31', lorentzian_fwhm_deg: '0.06' },
        reflections: q.reflections.map(r => ({ ...r, lorentz_polarization: String(r.lorentz_polarization) })),
        parameters: q.parameters.map(p => ({ ...p, bounds: p.bounds.map(String) })),
    } });
    q.held_out[0] = true;
    q.reflections[0].hkl[0] = 9;
    expect(wire.request.held_out[0]).toBe(false);
    expect(wire.request.reflections[0].hkl[0]).toBe(1);
});

it('refuses malformed or ambiguous input before crossing the worker boundary', () => {
    const q = request(), [coord, contrast] = q.parameters;
    const bad = [
        { version: 2 }, { source_sha256: '0' }, { operation_sha256: 'X'.repeat(64) },
        { cif: 'я'.repeat(65537) }, { x_deg: new Array(200001) }, { sigma: [] },
        { fixed_background: new Array(12) }, { intensity: [Infinity, ...q.intensity.slice(1)] },
        { sigma: [0, ...q.sigma.slice(1)] }, { fixed_background: [-1, ...q.fixed_background.slice(1)] },
        { held_out: [1, ...q.held_out.slice(1)] }, { held_out: [true, ...q.held_out.slice(1)] },
        { geometry: { ...q.geometry, wavelength_a: NaN } },
        { reflections: [{ hkl: [1.5, 0, 0], lorentz_polarization: 1 }] },
        { reflections: [{ hkl: [1, 0], lorentz_polarization: 1 }] },
        { reflections: [{ hkl: [1, 0, 0], lorentz_polarization: Infinity }] },
        { reflections: [q.reflections[0], q.reflections[0]] },
        { parameters: [...q.parameters, coord] }, { parameters: [] }, { parameters: [coord, coord] },
        { parameters: [{ ...coord, occupant: 0 }] },
        { parameters: [{ ...coord, kind: 'unknown' }] }, { parameters: [{ ...coord, direction: -1 }] },
        { parameters: [{ ...contrast, to: 0 }] }, { parameters: [{ ...contrast, bounds: [0, NaN] }] },
        { parameters: [{ ...coord, bounds: [.02, .01] }] }, { parameters: [{ ...coord, bounds: [0, .1, .2] }] },
    ];
    for (const patch of bad) expect(() => wireStructureFitRequest({ ...q, ...patch } as StructureFitRequest))
        .toThrow('XRD_STRUCTURE_FIT_REQUEST');
});

it('retains explicit diagnostics without deriving offsets or a success state from rank alone', () => {
    const q = request(), r = report(q), s = r.result;
    expect(() => assertStructureFitReport(r, q)).not.toThrow();
    for (const status of ['not-separated', 'alternative-minima', 'active-bound', 'solver-stopped']) {
        const result = { ...s, status, offsets: null, solver_stop: 'iteration-limit' };
        expect(() => assertStructureFitReport({ ...r, result }, q)).not.toThrow();
        expect(() => assertStructureFitReport({ ...r, result: { ...result, offsets: s.offsets } }, q))
            .toThrow('XRD_STRUCTURE_FIT_RESULT');
    }
    const limited = { ...s, status: 'not-separated', projected_rank: 2, offsets: null,
        sensitivity: { ...s.sensitivity, rank: 2, condition: null, independent: [true, false, false] } };
    expect(() => assertStructureFitReport({ ...r, result: limited }, q)).not.toThrow();
    const noSignal = { ...limited, projected_rank: 0, scale: 0, sensitivity: null, sensitivity_stable: false };
    expect(() => assertStructureFitReport({ ...r, result: noSignal }, q)).not.toThrow();
});

it('rejects stale model identities and invalid worker metadata', () => {
    const q = request(), r = report(q);
    for (const patch of [
        { version: 0 }, { method: 'fit' }, { source_sha256: 'a'.repeat(64) }, { operation_sha256: 'a'.repeat(64) },
        { request_sha256: 'a'.repeat(63) }, { request_sha256: '0'.repeat(64) + '\n' }, { result: null },
    ]) expect(() => assertStructureFitReport({ ...r, ...patch }, q)).toThrow('XRD_STRUCTURE_FIT_RESULT');
});

it('refuses unsupported offsets and inconsistent solver, row or sensitivity diagnostics', () => {
    const q = request(), r = report(q), s = r.result.sensitivity;
    const invalid = [
        { status: 'converged' }, { offsets: null }, { offsets: [] }, { offsets: [0, 0, Infinity] },
        { offsets: [0, .31, 0] }, { offsets: [0, -.3, 0] }, { offsets: new Array(3) },
        { projected_rank: 4 }, { training_points: 9, held_out_points: 3 }, { holdout_chi2: -1 },
        { train_chi2: NaN }, { scale: Infinity }, { solver_stop: 'gradient' }, { solver_stop: 'iteration-limit' },
        { solver_trials: ['step'] }, { solver_trials: ['step', 'unknown', 'step'] },
        { profile_evaluations: 1.5 }, { sensitivity_stable: false }, { sensitivity: null },
        ...[
            { raw_norms: [1, 2] }, { projected_norms: [0, NaN, 1] }, { retained: [1, 1, 1.1] },
            { retained: [.1, .8, 1] },
            { independent: [true, true, 1] }, { independent: [true, true, false] }, { condition: null },
            { condition: Infinity }, { rank: 2 }, { projected_norms: [8, 4, .1] },
        ].map(p => ({ sensitivity: { ...s, ...p } })),
    ];
    for (const patch of invalid) expect(() => assertStructureFitReport({ ...r, result: { ...r.result, ...patch } }, q))
        .toThrow('XRD_STRUCTURE_FIT_RESULT');
});

const worker = process.env.APIO_XRD_WORKER_EXE;
it.runIf(worker)('round-trips an explicit synthetic mixed-site CIF through all three parameter kinds', () => {
    const q = request();
    const output = execFileSync(worker!, [], {
        input: JSON.stringify(wireStructureFitRequest(q)), windowsHide: true, encoding: 'utf8', timeout: 15000,
    });
    const frame = output.split(/\r?\n/).find(s => s.startsWith('R'));
    if (!frame) throw new Error('Missing native result');
    const value: unknown = JSON.parse(frame.slice(1));
    assertStructureFitReport(value, q);
    // Every observed intensity is below the fixed background.
    expect(value.result).toMatchObject({ status: 'not-separated', scale: 0, offsets: null, sensitivity: null });
}, 20000);

it('requires the catalog identity and a strict observation envelope in bound ADP transport', () => {
    const fit = request();
    const catalog = { min_two_theta_deg: 10, max_two_theta_deg: 12.000000000000002, catalog_sha256: 'a'.repeat(64) };
    const q = { fit, catalog };
    const response = { ...report(fit), method: 'fixed-profile-structure-fit-adp-catalog-v1',
        fixed_anisotropic_count: 2, catalog_sha256: catalog.catalog_sha256 };
    expect(wireCatalogBoundStructureFitRequest(q)).toMatchObject({
        action: 'fit-structure-fixed-adp-catalog-v1',
        request: { catalog: { ...catalog, min_two_theta_deg: '10', max_two_theta_deg: '12.000000000000002' } },
    });
    expect(() => assertCatalogBoundStructureFitReport(response, q)).not.toThrow();
    expect(() => assertCatalogBoundStructureFitReport({ ...response, catalog_sha256: 'b'.repeat(64) }, q)).toThrow('XRD_STRUCTURE_FIT_RESULT');
    expect(() => assertCatalogBoundStructureFitReport({ ...response, method: 'fixed-profile-structure-fit-adp-v1' }, q)).toThrow('XRD_STRUCTURE_FIT_RESULT');
    expect(() => wireCatalogBoundStructureFitRequest({fit,catalog:{...catalog,min_two_theta_deg:10.5}}))
        .toThrow('XRD_STRUCTURE_FIT_REQUEST');
});
