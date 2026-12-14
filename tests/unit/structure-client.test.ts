
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { XrdClient } from '../../src/features/analysis/xrd/client';
import type { StructureFitRequest, StructureFitReport } from '../../src/features/analysis/xrd/structureTransport';

const native = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => native);

const cif = 'data_demo\n';
const sha = createHash('sha256').update(cif).digest('hex');
const operation = 'a'.repeat(64);
const shape = () => ({
    version: 1 as const, engine_version: 'apio-xrd-1',
    source_sha256: sha, operation_sha256: operation,
    operation_tag: '_space_group_symop_operation_xyz',
    operation_count: 1, expanded_atom_count: 1,
    declared_names: { number: null, hermann_mauguin: null, hall: null },
    cell: { lengths_a: [5, 6, 7], angles_deg: [90, 90, 90] },
    sites: [{ index: 0, label: 'C1', fractional: [0, 0, 0], multiplicity: 1,
        occupants: [{ index: 0, label: 'C1', element: 'C', occupancy: 1, b_iso_a2: 0.1, oxidation: 0 }],
        fractional_basis: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], stabilizer_count: 1, motion_refusal: null }],
    limits: { max_cif_bytes: 131072, max_tokens: 4096, max_operations: 192, max_sites: 512, max_expanded_atoms: 4096, max_report_bytes: 1048576 },
    diagnostic_codes: [], notes: [],
});
function request(): StructureFitRequest {
    const x_deg = Array.from({ length: 12 }, (_, i) => 12 + i * .04);
    return {
        version: 1, cif, source_sha256: sha, operation_sha256: operation,
        x_deg, intensity: x_deg.map((_, i) => i ? 4.5 : -0), sigma: x_deg.map(() => .8000000000000002),
        fixed_background: x_deg.map(() => 2), held_out: x_deg.map((_, i) => i === 5 || i === 6),
        geometry: { wavelength_a: 1.540593, gaussian_fwhm_deg: .31, lorentzian_fwhm_deg: .06 },
        reflections: [{ hkl: [1, 0, 0], lorentz_polarization: 1 }],
        parameters: [{ kind: 'coordinate', site: 0, direction: 0, bounds: [-.05, .05] }],
    };
}
function report(): StructureFitReport {
    return {
        version: 1, method: 'fixed-profile-structure-fit-v1', source_sha256: sha,
        operation_sha256: operation, request_sha256: 'c'.repeat(64),
        result: {
            status: 'supported-local', projected_rank: 1, offsets: [0.01], scale: 2,
            train_chi2: 12, holdout_chi2: 2, training_points: 10, held_out_points: 2,
            solver_stop: 'gradient', solver_trials: ['gradient', 'stalled', 'objective'],
            sensitivity: { rank: 1, condition: 1, raw_norms: [2], projected_norms: [1.5], retained: [.75], independent: [true] },
            sensitivity_stable: true, profile_evaluations: 27,
        },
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

it('checks the returned inspection by hashing the exact CIF bytes', async () => {
    broker(wire => {
        expect(wire).toEqual({ action: 'inspect-structure-v1', request: { version: 1, cif } });
        return shape();
    });
    const run = () => new XrdClient().run({ action: 'inspect-structure-v1', request: { version: 1, cif } });
    expect(await run()).toEqual(shape());
    broker(() => ({ ...shape(), source_sha256: 'b'.repeat(64) }));
    await expect(run()).rejects.toThrow('XRD_STRUCTURE_INSPECT_RESULT');
});

it('sends exact guarded fit decimals and refuses estimates for unseparated reports', async () => {
    const input = request(), before = structuredClone(input);
    broker(wire => {
        expect(wire).toMatchObject({ action: 'fit-structure-v1', request: {
            cif, x_deg: input.x_deg.map(String), intensity: ['-0', ...input.intensity.slice(1).map(String)],
            sigma: input.sigma.map(String), held_out: input.held_out,
        } });
        return report();
    });
    const fit = () => new XrdClient().run({ action: 'fit-structure-v1', request: input });
    expect(await fit()).toEqual(report());
    expect(input).toEqual(before);
    const malformed = report();
    malformed.result.status = 'not-separated';
    broker(() => malformed);
    await expect(fit()).rejects.toThrow();
});

it('uses only the opt-in fixed ADP routes and binds each snapshot to the original CIF', async () => {
    const input = request(), client = new XrdClient();
    const inspected = {
        ...shape(), method: 'fixed-adp-structure-inspection-v1', fixed_anisotropic_count: 1,
        notes: ['XRD_STRUCTURE_FIXED_ANISOTROPIC'],
    };
    const site = inspected.sites[0];
    const expected = { ...inspected, sites: [{ ...site, occupants: [
        { ...site.occupants[0], b_iso_a2: null, fixed_anisotropic: true },
    ] }] };
    broker(wire => {
        expect(wire).toEqual({ action: 'inspect-structure-fixed-adp-v1', request: { version: 1, cif } });
        return expected;
    });
    const inspect = () => client.run({ action: 'inspect-structure-fixed-adp-v1', request: { version: 1, cif } });
    expect((await inspect()).sites[0].occupants[0].b_iso_a2).toBeNull();
    broker(() => shape());
    await expect(inspect()).rejects.toThrow('XRD_STRUCTURE_INSPECT_RESULT');
    broker(() => ({ ...expected, source_sha256: '9'.repeat(64) }));
    await expect(inspect()).rejects.toThrow('XRD_STRUCTURE_INSPECT_RESULT');

    const fixed = { ...report(), method: 'fixed-profile-structure-fit-adp-v1', fixed_anisotropic_count: 1 };
    broker(wire => {
        expect(wire).toMatchObject({ action: 'fit-structure-fixed-adp-v1', request: {
            cif, source_sha256: sha, operation_sha256: operation,
            sigma: request().sigma.map(String), intensity: ['-0', ...request().intensity.slice(1).map(String)],
            geometry: { wavelength_a: '1.540593', gaussian_fwhm_deg: '0.31', lorentzian_fwhm_deg: '0.06' },
            parameters: [{ kind: 'coordinate', site: 0, direction: 0, bounds: ['-0.05', '0.05'] }],
        } });
        return fixed;
    });
    const pending = client.run({ action: 'fit-structure-fixed-adp-v1', request: input });
    input.cif += '# stale';
    input.intensity[0] = 77;
    expect((await pending).fixed_anisotropic_count).toBe(1);
    await expect(client.run({ action: 'fit-structure-fixed-adp-v1', request: input }))
        .rejects.toThrow('XRD_STRUCTURE_STALE');
});

it('does not downgrade fixed ADP fit responses or bypass fit diagnostics', async () => {
    const client = new XrdClient(), scalar = report();
    const fixed = { ...scalar, method: 'fixed-profile-structure-fit-adp-v1', fixed_anisotropic_count: 1 };
    for (const patch of [
        { method: scalar.method }, { fixed_anisotropic_count: undefined }, { fixed_anisotropic_count: 0 },
        { fixed_anisotropic_count: 1.5 }, { fixed_anisotropic_count: 513 },
        { source_sha256: 'f'.repeat(64) }, { operation_sha256: '9'.repeat(64) }, { request_sha256: 'bad' },
        { result: { ...scalar.result, status: 'not-separated' } }, { result: { ...scalar.result, offsets: [1] } },
    ]) {
        broker(() => ({ ...fixed, ...patch }));
        await expect(client.run({ action: 'fit-structure-fixed-adp-v1', request: request() }))
            .rejects.toThrow('XRD_STRUCTURE_FIT_RESULT');
    }
    broker(() => ({ ...scalar, fixed_anisotropic_count: 1 }));
    await expect(client.run({ action: 'fit-structure-v1', request: request() })).rejects.toThrow('XRD_STRUCTURE_FIT_RESULT');
});

const exe = process.env.APIO_XRD_WORKER_EXE, fixture = process.env.APIO_STRUCTURE_WORKER_FIXTURE;
const fixedFixture = process.env.APIO_FIXED_ADP_WORKER_FIXTURE;
function nativeRequest(file: string, bound=false): StructureFitRequest {
    const { request } = JSON.parse(readFileSync(file, 'utf-8'));
    const encoded = bound ? request.fit : request;
    const input: StructureFitRequest = {
        ...encoded,
        x_deg: encoded.x_deg.map(Number), intensity: encoded.intensity.map(Number),
        sigma: encoded.sigma.map(Number), fixed_background: encoded.fixed_background.map(Number),
        geometry: Object.fromEntries(Object.entries(encoded.geometry).map(([k, v]) => [k, Number(v)])),
        reflections: encoded.reflections.map((r: { hkl: number[]; lorentz_polarization: string }) =>
            ({ ...r, lorentz_polarization: Number(r.lorentz_polarization) })),
        parameters: encoded.parameters.map((p: { bounds: string[] }) => ({ ...p, bounds: p.bounds.map(Number) })),
    };
    broker(wire => {
        const output = execFileSync(exe!, ['--apio-xrd-worker'], { input: JSON.stringify(wire),
            windowsHide: true, encoding: 'utf-8', timeout: 15000 });
        const frame = output.split(/\r?\n/).find(s => s.startsWith('R'));
        if (!frame) throw new Error(output);
        return JSON.parse(frame.slice(1));
    });
    return input;
}

it.skipIf(!exe || !fixedFixture)('keeps the fixed tensor distinct from Biso through native inspection and fitting', async () => {
    const input = nativeRequest(fixedFixture!);
    const client = new XrdClient();
    const inspected = await client.run({ action: 'inspect-structure-fixed-adp-v1', request: { version: 1, cif: input.cif } });
    expect(inspected.source_sha256).toBe(input.source_sha256);
    expect(inspected.operation_sha256).toBe(input.operation_sha256);
    expect(inspected.fixed_anisotropic_count).toBe(1);
    expect(inspected.sites[0].occupants[0]).toMatchObject({ label: 'C1', fixed_anisotropic: true, b_iso_a2: null });
    expect(inspected.sites[1].occupants[0]).toMatchObject({ label: 'O1', fixed_anisotropic: false, b_iso_a2: .65 });
    const fit = await client.run({ action: 'fit-structure-fixed-adp-v1', request: input });
    expect(fit.fixed_anisotropic_count).toBe(inspected.fixed_anisotropic_count);
    expect(fit.result.status).toBe('supported-local');
    expect(fit.result.offsets).toEqual([expect.closeTo(.021879808695904696, 9)]);
});

it.skipIf(!exe || !fixture)('runs inspection, catalog preview and typed fit through the real native worker', async () => {
    const input = nativeRequest(fixture!);
    const client = new XrdClient();
    const inspected = await client.run({ action: 'inspect-structure-v1', request: { version: 1, cif: input.cif } });
    expect(inspected.source_sha256).toBe(input.source_sha256);
    expect(inspected.operation_sha256).toBe(input.operation_sha256);
    const preview = await client.run({action:'summarize-structure-catalog-v1', request:{
        version: 1, cif: input.cif, source_sha256: inspected.source_sha256, operation_sha256: inspected.operation_sha256,
        min_two_theta_deg: 9.876, max_two_theta_deg: 33.234, wavelength_a: input.geometry.wavelength_a,
    }});
    expect(preview.signed_center_count).toBeGreaterThan(0);
    expect(preview.signed_center_count % 2).toBe(0);
    expect(preview.center_span_deg![0]).toBeGreaterThan(9.876);
    expect(preview.center_span_deg![1]).toBeLessThan(33.234);
    const result = await client.run({ action: 'fit-structure-v1', request: input });
    expect(result.result.status).toBe('supported-local');
    expect(result.result.projected_rank).toBe(2);
    expect(result.result.offsets).toEqual([expect.closeTo(.1389374995, 6), expect.closeTo(.4564088196, 6)]);
});

const boundFixture = process.env.APIO_CATALOG_ADP_WORKER_FIXTURE;
it.skipIf(!exe || !boundFixture)('binds the reviewed fixed ADP catalog to exact native fitting', async () => {
    const fit = nativeRequest(boundFixture!,true);
    const { request: { catalog: encoded } } = JSON.parse(readFileSync(boundFixture!, 'utf-8'));
    const catalog = { catalog_sha256: encoded.catalog_sha256,
        min_two_theta_deg: Number(encoded.min_two_theta_deg), max_two_theta_deg: Number(encoded.max_two_theta_deg) };
    const client = new XrdClient();
    const reviewed = await client.run({action:'summarize-structure-catalog-fixed-adp-v1', request:{
        version: 1, cif: fit.cif, source_sha256: fit.source_sha256, operation_sha256: fit.operation_sha256,
        min_two_theta_deg: catalog.min_two_theta_deg, max_two_theta_deg: catalog.max_two_theta_deg,
        wavelength_a: fit.geometry.wavelength_a,
    }});
    expect(reviewed.catalog_sha256).toBe(catalog.catalog_sha256);
    expect(reviewed.signed_center_count).toBe(1280);
    expect(reviewed.fixed_anisotropic_count).toBe(1);
    const result = await client.run({action:'fit-structure-fixed-adp-catalog-v1',request:{fit,catalog}});
    expect(result.catalog_sha256).toBe(reviewed.catalog_sha256);
    expect(result.result.status).toBe('supported-local');
    expect(result.result.offsets).toEqual([expect.closeTo(.022013921948203286, 8)]);
}, 30000);