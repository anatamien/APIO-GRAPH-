import { test, expect, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { xrdFixture } from '../fixtures/xrd';
import { installXrdBridge } from '../fixtures/xrdBridge';
import { analysisRunLabel } from './helpers';
import type { FixedAdpStructureInspectReport, StructureInspectReport } from '../../src/features/analysis/xrd/structureInspectTransport';

const cif = `data_synthetic
_cell_length_a 8
_cell_length_b 9
_cell_length_c 10
_cell_angle_alpha 90
_cell_angle_beta 95
_cell_angle_gamma 90
_space_group_name_H-M_alt 'P -1'
_space_group_IT_number 2
loop_
_space_group_symop_operation_xyz
'x,y,z'
'-x,-y,-z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0 0 0 0.25 1.2
O1 O 0 0 0 0.75 0.8
Si1 Si 0.125 0.25 0.375 1 0
`;
const file = (text = cif) => ({ name: 'Mixed.cif', mimeType: 'text/plain', buffer: Buffer.from(text) });
const digest = (text: string) => createHash('sha256').update(text).digest('hex');
const inspect = 'Inspect CIF structure: Mixed';

// Mock only the broker. The real XrdClient and its decoder verify the CIF digest and site contract.
async function prepare(page: Page, language = 'en', native = true, initialCif = cif) {
    const ru = language === 'ru';
    await page.addInitScript(settings => localStorage.setItem('apio.settings', JSON.stringify(settings)),
        { language, density: 'compact', theme: ru ? 'dark' : 'light' });
    await page.goto('/');
    const { project } = xrdFixture();
    await page.locator('input[type=file]').setInputFiles({
        name: 'Synthetic.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(project)),
    });
    if (native) {
        await installXrdBridge(page);
        await page.evaluate(() => {
            const state = Reflect.get(window, 'xrdTest'), bridge = Reflect.get(window, '__TAURI_INTERNALS__');
            const invoke = bridge.invoke;
            const actions = new Map<string, string>();
            const releases = new Map<string, number>();
            state.releases = releases;
            bridge.invoke = async (command: string, args: { requestId: string; request: { action: string; request: { cif: string } } }, options?: unknown) => {
                const response = await invoke(command, args, options);
                if (command === 'xrd_start') actions.set(args.requestId, args.request.action);
                if (command === 'xrd_cancel') releases.set(args.requestId, (releases.get(args.requestId) ?? 0) + 1);
                if (command === 'xrd_start' && args.request.action === 'inspect-structure-v1') {
                    const text = args.request.request.cif;
                    const sha = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
                    const label = text.includes('C2 C') ? 'C2' : 'C1';
                    const report: StructureInspectReport = {
                        version: 1, engine_version: 'apio-xrd-1',
                        source_sha256: Array.from(new Uint8Array(sha), n => n.toString(16).padStart(2, '0')).join(''),
                        operation_sha256: 'a'.repeat(64), operation_tag: '_space_group_symop_operation_xyz',
                        operation_count: 2, declared_names: { number: 2, hermann_mauguin: 'P -1', hall: null },
                        cell: { lengths_a: [8, 9, 10], angles_deg: [90, 95, 90] }, expanded_atom_count: 3,
                        sites: [
                            { index: 0, label, fractional: [0, 0, 0], multiplicity: 1,
                                occupants: [
                                    { index: 0, label, element: 'C', occupancy: .25, b_iso_a2: 1.2, oxidation: 0 },
                                    { index: 1, label: 'O1', element: 'O', occupancy: .75, b_iso_a2: .8, oxidation: 0 },
                                ], fractional_basis: [], stabilizer_count: 2, motion_refusal: null },
                            { index: 1, label: 'Si1', fractional: [.125, .25, .375], multiplicity: 2,
                                occupants: [{ index: 0, label: 'Si1', element: 'Si', occupancy: 1, b_iso_a2: 0, oxidation: 0 }],
                                fractional_basis: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], stabilizer_count: 1, motion_refusal: null },
                        ],
                        limits: { max_cif_bytes: 131072, max_tokens: 4096, max_operations: 192, max_sites: 512,
                            max_expanded_atoms: 4096, max_report_bytes: 1048576 },
                        diagnostic_codes: [], notes: ['XRD_STRUCTURE_PARSER_DEFAULTS_POSSIBLE'],
                    };
                    if (state.refuse) Object.assign(report.sites[0], {
                        fractional_basis: null, stabilizer_count: null, motion_refusal: 'XRD_STRUCTURE_SITE_BASIS',
                    });
                    if (state.badHash) report.source_sha256 = 'f'.repeat(64);
                    state.result = report;
                }
                if (command === 'xrd_start' && args.request.action === 'inspect-structure-fixed-adp-v1') state.result = state.adp;
                if (command === 'xrd_result' && state.delay) {
                    state.delay = false;
                    let delivered!: () => void;
                    const returned = new Promise<void>(resolve => { delivered = resolve; });
                    await new Promise<void>(resolve => {
                        state.lateReply = {
                            id: args.requestId, action: actions.get(args.requestId), deliver: resolve, returned,
                        };
                    });
                    delivered();
                }
                return response;
            };
        });
    }
    await page.locator('.app-header').getByRole('button', { name: ru ? 'Математика' : 'Mathematics', exact: true }).click();
    await page.getByLabel(ru ? 'Операция' : 'Operation', { exact: true }).selectOption('xrd-fit');
    const panel = page.locator('.xrd-panel');
    await panel.getByLabel(ru ? 'Добавить CIF…' : 'Add CIF…', { exact: true }).setInputFiles(file(initialCif));
    return panel;
}

async function finishCancelledReply(page: Page, expectedAction: string) {
    const evidence = await page.evaluate(async () => {
        const { lateReply, releases } = Reflect.get(window, 'xrdTest');
        const before = releases.get(lateReply.id) ?? 0;
        lateReply.deliver();
        await lateReply.returned;
        // The real client observes AbortSignal/finally in the promise microtasks.
        // Yield one task after the mock returns the stale native reply.
        await new Promise<void>(resolve => setTimeout(resolve, 0));
        return { action: lateReply.action, before, after: releases.get(lateReply.id) ?? 0 };
    });
    // The particular obsolete job must already have been cancelled. Its late
    // result must not need a second release or replace any newer UI below.
    expect(evidence).toEqual({ action: expectedAction, before: 1, after: 1 });
}

async function saved(page: Page) {
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').saved = []; });
    await page.locator('.app-header').getByRole('button', { name: 'Save', exact: true }).click();
    await expect.poll(() => page.evaluate(() => Reflect.get(window, 'xrdTest').saved.length)).toBeGreaterThan(0);
    return page.evaluate(() => JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window, 'xrdTest').saved))));
}

test('inspection reads one exact CIF on demand without changing the saved project or running a fit', async ({ page }) => {
    const panel = await prepare(page);
    const before = await saved(page);
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests)).toEqual([]);
    await panel.getByRole('button', { name: inspect, exact: true }).click();
    const report = panel.locator('.xrd-structure-report');
    await expect(report).toContainText('Listed symmetry operations: 2');
    await expect(report).toContainText('Positions after symmetry: 3');
    await expect(report).toContainText('P -1');
    await expect(report).toContainText('Fixed by symmetry');
    await expect(report).toContainText('C1');
    await expect(report).toContainText('0.25');
    await expect(report).toContainText('O1');
    await expect(report).toContainText('0.75');
    await report.getByLabel('Atomic site', { exact: true }).selectOption('1');
    await expect(report).toContainText('Local fractional directions');
    await expect(report).toContainText('0.375');
    await expect(report).not.toContainText('Fixed by symmetry');
    await report.getByText('Source and limits', { exact: true }).click();
    await expect(report).toContainText(digest(cif));
    await expect(report).toContainText('_space_group_symop_operation_xyz');
    await expect(report).not.toContainText('data_synthetic');
    await page.setViewportSize({ width: 1024, height: 768 });
    expect(await panel.evaluate(e => e.scrollWidth <= e.clientWidth)).toBe(true);
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests))
        .toEqual([{ action: 'inspect-structure-v1', request: { version: 1, cif } }]);
    // Saving always stamps project.updatedAt. Every other field must be identical.
    expect(await saved(page)).toEqual({ ...before, project: { ...before.project, updatedAt: expect.any(String) } });
    await panel.getByRole('button', { name: 'Hide inspection', exact: true }).click();
    await expect(report).toHaveCount(0);
});

test('native error, refusal and digest mismatch remain distinct and localized', async ({ page }) => {
    const panel = await prepare(page, 'ru');
    const button = panel.getByRole('button', { name: 'Проверить структуру CIF: Mixed', exact: true });
    const card = panel.locator('.xrd-structure-inspection');
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').error = 'XRD_STRUCTURE_EXPLICIT_SYMMETRY_REQUIRED: secret'; });
    await button.click();
    await expect(card.getByRole('alert')).toContainText('список операций симметрии');
    await expect(card).not.toContainText('secret');
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').error = 'XRD_STRUCTURE_CIF: secret'; });
    await button.click();
    await expect(card.getByRole('alert')).toContainText('1/2t');
    await expect(card.getByRole('button', { name: /VESTA/ })).toHaveCount(0);
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').error = 'XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED'; });
    await button.click();
    await expect(card.getByRole('alert')).toContainText('Uani');
    await expect(card.getByRole('alert')).toContainText('не заменяет их на Biso');
    await expect(card).not.toContainText('1/2t');
    await page.evaluate(() => Object.assign(Reflect.get(window, 'xrdTest'), { error: '', badHash: true }));
    await button.click();
    await expect(card.getByRole('alert')).toContainText('ответ');
    await expect(card.locator('.xrd-structure-report')).toHaveCount(0);
    await page.evaluate(() => Object.assign(Reflect.get(window, 'xrdTest'), { badHash: false, refuse: true }));
    await button.click();
    await expect(card).toContainText('Не удалось определить');
    await expect(card).not.toContainText('зафиксированы симметрией');
    await card.getByText('Источник и ограничения', { exact: true }).click();
    await page.setViewportSize({ width: 1024, height: 768 });
    expect(await panel.evaluate(e => e.scrollWidth <= e.clientWidth)).toBe(true);
});

test('cancel releases native actions and a late reply cannot replace a newly added same-name file', async ({ page }) => {
    const panel = await prepare(page);
    await panel.getByLabel('Wavelength λ₁, Å', { exact: true }).fill('1.5406');
    await panel.getByLabel('Confirm 2θ / intensity assignment', { exact: true }).check();
    const run = panel.getByRole('button', { name: analysisRunLabel, exact: true });
    const read = panel.getByRole('button', { name: inspect, exact: true });
    await expect(run).toBeEnabled();
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').gate = true; });
    await read.click();
    await expect(run).toBeDisabled();
    await expect(panel.getByLabel('Open TXT / RASX…', { exact: true })).toBeDisabled();
    await panel.getByRole('button', { name: 'Cancel inspection', exact: true }).click();
    await expect(run).toBeEnabled();
    await expect.poll(() => page.evaluate(() => Reflect.get(window, 'xrdTest').cancelled)).toBeGreaterThan(0);
    await page.evaluate(() => Object.assign(Reflect.get(window, 'xrdTest'), { gate: false, delay: true }));
    await read.click();
    await expect.poll(() => page.evaluate(() => !!Reflect.get(window, 'xrdTest').lateReply)).toBe(true);
    await panel.getByRole('button', { name: 'Remove phase: Mixed', exact: true }).click();
    const replacement = cif.replace('C1 C', 'C2 C');
    await panel.getByLabel('Add CIF…', { exact: true }).setInputFiles(file(replacement));
    await read.click();
    const report = panel.locator('.xrd-structure-report');
    await expect(report).toContainText('C2');
    await finishCancelledReply(page, 'inspect-structure-v1');
    await expect(report).toContainText(digest(replacement));
    await expect(report).not.toContainText(digest(cif));
    await expect(panel.locator('.xrd-structure-inspection').getByRole('alert')).toHaveCount(0);
});

test('browser-only sessions never attempt native inspection', async ({ page }) => {
    const panel = await prepare(page, 'en', false);
    await expect(panel.getByRole('button', { name: inspect, exact: true })).toBeDisabled();
    await expect(panel.locator('.xrd-structure-inspection')).toContainText('desktop app');
});

test('inspection does not rerun or discard an existing legacy preview', async ({ page }) => {
    const panel = await prepare(page);
    await panel.getByLabel('Wavelength λ₁, Å', { exact: true }).fill('1.5406');
    await panel.getByLabel('Confirm 2θ / intensity assignment', { exact: true }).check();
    await panel.getByRole('button', { name: analysisRunLabel, exact: true }).click();
    const apply = panel.getByRole('button', { name: 'Add result', exact: true });
    await expect(apply).toBeEnabled();
    await panel.getByRole('button', { name: inspect, exact: true }).click();
    await expect(panel.locator('.xrd-structure-report')).toBeVisible();
    await expect(apply).toBeEnabled();
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests.map((r: { action: string }) => r.action)))
        .toEqual(['fit', 'inspect-structure-v1']);
});

test('UTF-8 budget and a Rigaku replacement cell cannot silently change the inspected source', async ({ page }) => {
    const panel = await prepare(page);
    const add = panel.getByLabel('Add CIF…', { exact: true });
    const remove = panel.getByRole('button', { name: 'Remove phase: Mixed', exact: true });
    const button = panel.getByRole('button', { name: inspect, exact: true });
    await remove.click();
    await add.setInputFiles(file(cif + '# ' + 'Ж'.repeat(65536)));
    await button.click();
    await expect(panel.locator('.xrd-structure-inspection').getByRole('alert')).toContainText('128 KiB');
    await remove.click();
    await add.setInputFiles(file('# APIO_RIGAKU_CELL_V1 marker\n' + cif));
    await expect(button).toBeDisabled();
    await expect(panel.locator('.xrd-structure-inspection')).toContainText('original CIF cell');
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests)).toEqual([]);
});

const source = cif.replace('data_synthetic', 'data_VESTA_demo').replace("'-x,-y,-z'", "'-x+1/2t,-y,-z' # +1/2t").replaceAll('\n', '\r\n');
const copy = source.replace('-x+1/2t', '-x+1/2');

async function vestaCard(page: Page) {
    const panel = await prepare(page, 'en', true, source);
    await page.evaluate(preview => {
        const state = Reflect.get(window, 'xrdTest'), bridge = Reflect.get(window, '__TAURI_INTERNALS__');
        const invoke = bridge.invoke;
        bridge.invoke = async (command: string, args: { request: { action: string; request: { cif: string } } }, options?: unknown) => {
            const response = await invoke(command, args, options);
            if (command === 'xrd_start') {
                const { action, request } = args.request;
                state.error = '';
                if (action === 'preview-vesta-operations-v1') state.result = preview;
                if (action === 'inspect-structure-v1') {
                    if (request.cif === preview.normalized_cif) {
                        state.error = state.copyError || '';
                        state.result.operation_sha256 = state.mismatch ? 'f'.repeat(64) : preview.operation_sha256;
                    } else state.error = state.rejection || 'XRD_STRUCTURE_CIF: hidden';
                }
            }
            return response;
        };
    }, {
        version: 1, method: 'vesta-half-translation-v1', source_sha256: digest(source), normalized_sha256: digest(copy),
        operation_tag: '_space_group_symop_operation_xyz', operation_count: 2, replacement_count: 1, normalized_cif: copy,
        operation_sha256: 'e62780cb587400f8c7c7a3f54db6b92bd9b6951575874feb2b18dd5ae46c2ff2',
        changes: [{ line: 13, operation_index: 1, source: '-x+1/2t,-y,-z', target: '-x+1/2,-y,-z', replacements: 1 }],
    });
    return panel.locator('.xrd-structure-inspection');
}

test('VESTA preview requires two explicit choices and keeps the original source and project', async ({ page }) => {
    const card = await vestaCard(page), before = await saved(page);
    const preview = card.getByRole('button', { name: 'Preview VESTA copy', exact: true });
    const check = card.getByRole('button', { name: 'Inspect copy', exact: true });
    const original = card.getByRole('button', { name: inspect, exact: true });
    await expect(preview).toHaveCount(0);
    await original.click();
    await expect(preview).toBeVisible();
    await expect(check).toHaveCount(0);
    await preview.click();
    const review = card.getByRole('region', { name: 'Temporary VESTA copy' });
    await expect(review).toContainText('Listed symmetry operations: 2');
    await expect(review).toContainText('Replacements: 1');
    await expect(review).toContainText('Line 13 · Operation 2');
    await expect(review).toContainText('-x+1/2t,-y,-z → -x+1/2,-y,-z');
    await expect(review).toContainText(digest(source));
    await expect(review).toContainText(digest(copy));
    await expect(card.locator('.xrd-structure-report')).toHaveCount(0);
    await expect(check).toBeEnabled();
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests.length)).toBe(2);
    await check.click();
    await expect(card.locator('.xrd-structure-report')).toContainText(digest(copy));
    await expect(review).toBeVisible();
    await page.setViewportSize({ width: 1024, height: 768 });
    await review.getByText('Source and copy hashes').click();
    expect(await card.evaluate(node => node.scrollWidth <= node.clientWidth)).toBe(true);
    await card.getByRole('button', { name: 'Hide inspection' }).click();
    await original.click();
    await expect(preview).toBeVisible();
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests)).toEqual([
        { action: 'inspect-structure-v1', request: { version: 1, cif: source } },
        { action: 'preview-vesta-operations-v1', request: { version: 1, cif: source } },
        { action: 'inspect-structure-v1', request: { version: 1, cif: copy } },
        { action: 'inspect-structure-v1', request: { version: 1, cif: source } },
    ]);
    expect(await saved(page)).toEqual({ ...before, project: { ...before.project, updatedAt: expect.any(String) } });
});

test('VESTA preview rejects unrelated failures, late cancellation and operation mismatch', async ({ page }) => {
    const card = await vestaCard(page);
    const preview = card.getByRole('button', { name: 'Preview VESTA copy', exact: true });
    const original = card.getByRole('button', { name: inspect, exact: true });
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').rejection = 'XRD_BUSY: XRD_STRUCTURE_CIF'; });
    await original.click();
    await expect(card.getByRole('alert')).toContainText('other XRD');
    await expect(preview).toHaveCount(0);
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').rejection = ''; });
    await original.click();
    await expect(preview).toBeVisible();
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').delay = true; });
    await preview.click();
    await expect.poll(() => page.evaluate(() => !!Reflect.get(window, 'xrdTest').lateReply)).toBe(true);
    await card.getByRole('button', { name: 'Cancel inspection' }).click();
    await original.click();
    await expect(preview).toBeVisible();
    await finishCancelledReply(page, 'preview-vesta-operations-v1');
    await expect(preview).toBeVisible();
    await preview.click();
    const check = card.getByRole('button', { name: 'Inspect copy', exact: true });
    await expect(check).toBeVisible();
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').mismatch = true; });
    await check.click();
    await expect(card.getByRole('alert')).toContainText('does not match');
    await expect(card.locator('.xrd-structure-report')).toHaveCount(0);
    await expect(preview).toHaveCount(0);
});

const tensorSource = `data_tensor
_cell_length_a 5
_cell_length_b 6
_cell_length_c 7
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_space_group_symop_operation_xyz
'x,y,z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_B_iso_or_equiv
C1 C 0.123 0.25 0.33 .
H1 H 0.3 0.4 0.5 0.6
loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
C1 0.018 0.012 0.022 -0.004 0.002 0.003
`;

const fixedButton = 'Inspect with fixed thermal tensors';
const unsupported = 'XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED';

test('fixed thermal inspection requires explicit consent and distinguishes a tensor from scalar H', async ({ page }) => {
    const panel = await prepare(page, 'en', true, tensorSource), before = await saved(page);
    const card = panel.locator('.xrd-structure-inspection');
    const fixed = card.getByRole('button', { name: fixedButton, exact: true });
    const read = card.getByRole('button', { name: inspect, exact: true });
    await expect(fixed).toHaveCount(0);
    await page.evaluate(error => { Reflect.get(window, 'xrdTest').error = error; }, unsupported);
    await read.click();
    await expect(fixed).toBeVisible();
    await expect(card.getByRole('button', { name: /VESTA/ })).toHaveCount(0);
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests)).toEqual([
        { action: 'inspect-structure-v1', request: { version: 1, cif: tensorSource } },
    ]);
    const report: FixedAdpStructureInspectReport = {
        version: 1, engine_version: 'apio-xrd-1', method: 'fixed-adp-structure-inspection-v1', fixed_anisotropic_count: 1,
        source_sha256: digest(tensorSource), operation_sha256: 'bb8869aa0f2c2e6386081119a98a1f7da8277cd56f71e0a1ec06fdbaa0445e19',
        operation_tag: '_space_group_symop_operation_xyz', operation_count: 1, expanded_atom_count: 2,
        cell: { lengths_a: [5, 6, 7], angles_deg: [90, 90, 90] },
        declared_names: { number: null, hermann_mauguin: null, hall: null },
        sites: [
            { index: 0, label: 'C1', fractional: [.123, .25, .33], multiplicity: 1,
                occupants: [{ index: 0, label: 'C1', element: 'C', occupancy: 1, b_iso_a2: null, fixed_anisotropic: true, oxidation: 0 }],
                fractional_basis: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], stabilizer_count: 1, motion_refusal: null },
            { index: 1, label: 'H1', fractional: [.3, .4, .5], multiplicity: 1,
                occupants: [{ index: 0, label: 'H1', element: 'H', occupancy: 1, b_iso_a2: .6, fixed_anisotropic: false, oxidation: 0 }],
                fractional_basis: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], stabilizer_count: 1, motion_refusal: null },
        ],
        limits: { max_cif_bytes: 131072, max_tokens: 4096, max_operations: 192, max_sites: 512, max_expanded_atoms: 4096, max_report_bytes: 1048576 },
        diagnostic_codes: [], notes: ['XRD_STRUCTURE_FIXED_ANISOTROPIC'],
    };
    await page.evaluate(adp => Object.assign(Reflect.get(window, 'xrdTest'), { error: '', adp }), report);
    await fixed.click();
    const result = card.locator('.xrd-structure-report'), atom = result.getByRole('listitem');
    await expect(result).toContainText('Fixed thermal tensors: 1');
    await expect(atom).toContainText('C1 (C)');
    await expect(atom).toContainText('Fixed anisotropic tensor');
    await expect(result).not.toContainText('Biso');
    await expect(result).not.toContainText('Only isotropic');
    await result.getByLabel('Atomic site', { exact: true }).selectOption('1');
    await expect(atom).toContainText('H1 (H)');
    await expect(atom).toContainText('Biso: 0.6 Å²');
    await expect(atom).not.toContainText('Fixed anisotropic tensor');
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests)).toEqual([
        { action: 'inspect-structure-v1', request: { version: 1, cif: tensorSource } },
        { action: 'inspect-structure-fixed-adp-v1', request: { version: 1, cif: tensorSource } },
    ]);
    expect(await saved(page)).toEqual({ ...before, project: { ...before.project, updatedAt: expect.any(String) } });

    // A previous fixed-tensor result may not replace an inspection of another file with the same name.
    await card.getByRole('button', { name: 'Hide inspection' }).click();
    await page.evaluate(error => { Reflect.get(window, 'xrdTest').error = error; }, unsupported);
    await read.click();
    await expect(fixed).toBeVisible();
    await page.evaluate(() => Object.assign(Reflect.get(window, 'xrdTest'), { delay: true, error: '' }));
    await fixed.click();
    await expect.poll(() => page.evaluate(() => !!Reflect.get(window, 'xrdTest').lateReply)).toBe(true);
    await panel.getByRole('button', { name: 'Remove phase: Mixed' }).click();
    await panel.getByLabel('Add CIF…', { exact: true }).setInputFiles(file());
    await read.click();
    await expect(result).toContainText(digest(cif));
    await finishCancelledReply(page, 'inspect-structure-fixed-adp-v1');
    await expect(result).not.toContainText('Fixed thermal tensors');
    await expect(result).toContainText('Biso: 1.2 Å²');
});

test('a rejected fixed tensor is localized and never retried automatically', async ({ page }) => {
    const panel = await prepare(page, 'ru', true, tensorSource);
    const fixed = panel.getByRole('button', { name: 'Проверить с фиксированными тензорами', exact: true });
    const card = panel.locator('.xrd-structure-inspection');
    await page.evaluate(error => { Reflect.get(window, 'xrdTest').error = error; }, unsupported);
    await panel.getByRole('button', { name: 'Проверить структуру CIF: Mixed' }).click();
    await expect(fixed).toBeVisible();
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').error = 'XRD_STRUCTURE_ADP_SITE: secret'; });
    await fixed.click();
    await expect(card.getByRole('alert')).toContainText('метки');
    await expect(card).not.toContainText('secret');
    await expect(fixed).toHaveCount(0);
    await expect(card.locator('.xrd-structure-report')).toHaveCount(0);
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests.length)).toBe(2);
});

test('VESTA copy failures never offer fixed thermal inspection', async ({ page }) => {
    const card = await vestaCard(page);
    await card.getByRole('button', { name: inspect, exact: true }).click();
    await card.getByRole('button', { name: 'Preview VESTA copy' }).click();
    await page.evaluate(error => { Reflect.get(window, 'xrdTest').copyError = error; }, unsupported);
    await card.getByRole('button', { name: 'Inspect copy' }).click();
    await expect(card.getByRole('alert')).toContainText('Uani');
    await expect(card.getByRole('button', { name: fixedButton })).toHaveCount(0);
});
