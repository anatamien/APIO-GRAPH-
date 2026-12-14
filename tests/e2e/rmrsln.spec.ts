import { test, expect, type Page } from '@playwright/test';
import { spawn } from 'node:child_process';
import { analysisRunLabel } from './helpers';
import { xrdFixture } from '../fixtures/xrd';
import { syntheticRmrsln, rmrslnFixture } from '../fixtures/rmrsln';
import { installXrdBridge } from '../fixtures/xrdBridge';
import { readWorkspace, workspaceKind } from '../../src/features/workspace/archive';
import type { ProjectDocument } from '../../src/domain/model';
async function saved(page: Page) {
    await page.evaluate(() => Reflect.get(window, 'xrdTest').saved = []);
    await page.locator('.app-header').getByRole('button', { name: /^(Save|Сохранить)$/, exact: true }).click();
    await expect.poll(() => page.evaluate(() => Reflect.get(window, 'xrdTest').saved.length)).toBeGreaterThan(0);
    const bytes = Uint8Array.from(await page.evaluate(() => Reflect.get(window, 'xrdTest').saved as number[]));
    if (workspaceKind(bytes)) {
        const archive = await readWorkspace(bytes);
        return archive.graph(archive.manifest.activeId!);
    }
    return JSON.parse(new TextDecoder().decode(bytes)) as ProjectDocument;
}
async function setup(page: Page, real = false, ru = false, realFit = false, theme = 'light') {
    // Register the settings once; multiple init scripts have no guaranteed order.
    await page.addInitScript(settings => localStorage.setItem('apio.settings', JSON.stringify(settings)),
        { language: ru ? 'ru' : 'en', theme, density: 'compact' });
    const bootErrors: string[] = [];
    const onError = (error: Error) => bootErrors.push(error.message);
    page.on('pageerror', onError);
    try {
        const response = await page.goto('/');
        if (!response?.ok()) throw new Error('App navigation did not return a successful HTTP response');
        const projectPicker = page.locator('input[type=file][accept*=".aph"]');
        await projectPicker.waitFor({ state: 'attached', timeout: 20_000 });
        await expect(page.locator('html')).toHaveAttribute('lang', ru ? 'ru' : 'en');
        await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
        await projectPicker.setInputFiles({ name: 'Existing.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(xrdFixture().project)) });
    } catch (error) {
        throw new Error('RMRSln harness could not open the project picker. Page errors: '
            + (bootErrors.join('; ') || 'none reported'), { cause: error });
    } finally {
        page.off('pageerror', onError);
    }
    await installXrdBridge(page);
    if (real) {
        const exe = process.env.APIO_XRD_WORKER_EXE!;
        await page.exposeFunction('readRmrslnNative', async (values: number[], branch: string) => {
            const b = Buffer.from(branch), header = Buffer.alloc(8);
            header.write('APRM');
            header.writeUInt32LE(b.length, 4);
            return new Promise((resolve, reject) => { const child = spawn(exe, ['--apio-xrd-worker'], { windowsHide: true }), chunks: Buffer[] = []; child.stdout.on('data', b => chunks.push(b)); child.on('error', reject); child.on('close', code => { const output = Buffer.concat(chunks).toString(); if (code)
                reject(new Error(output.slice(1)));
            else
                resolve(JSON.parse(output.slice(1))); }); child.stdin.end(Buffer.concat([header, b, Buffer.from(values)])); });
        });
    }
    if (realFit) await page.exposeFunction('fitRmrslnNative', (request: unknown) =>
        new Promise((resolve, reject) => {
            const child = spawn(process.env.APIO_XRD_WORKER_EXE!, ['--apio-xrd-worker'], { windowsHide: true });
            const output: Buffer[] = [];
            child.stdout.on('data', chunk => output.push(chunk));
            child.on('error', reject);
            child.stdin.on('error', reject);
            child.on('close', code => {
                const wire = Buffer.concat(output).toString('utf8');
                const frame = wire.split(/\r?\n/).find(line => line.startsWith('R'));
                if (code || !frame) reject(new Error(wire));
                else resolve(JSON.parse(frame.slice(1)));
            });
            child.stdin.end(JSON.stringify(request));
        }));
    await page.evaluate(({ fixture, real, realFit }) => {
        const internals = Reflect.get(window, '__TAURI_INTERNALS__'), original = internals.invoke, state = Reflect.get(window, 'xrdTest');
        internals.invoke = async (command: string, args: unknown, options?: {
            headers?: Record<string, string>;
        }) => {
            if (command === 'xrd_start_archive') {
                const branch = options?.headers?.['x-apio-branch'] ?? '';
                state.error = '';
                try {
                    state.result = real ? await Reflect.get(window, 'readRmrslnNative')(Array.from(args as Uint8Array), branch) : { ...fixture, selected: branch ? fixture.selected : null };
                }
                catch (e) {
                    state.error = e instanceof Error ? e.message : String(e);
                }
                return;
            }
            if (realFit && command === 'xrd_start') {
                const request = (args as { request: unknown }).request;
                state.requests.push(request);
                state.error = '';
                try { state.result = await Reflect.get(window, 'fitRmrslnNative')(request); }
                catch (e) { state.error = String(e); }
                return;
            }
            return original(command, args, options);
        };
    }, { fixture: rmrslnFixture(), real, realFit });
    await page.locator('.app-header').getByRole('button', { name: ru ? 'Математика' : 'Mathematics', exact: true }).click();
    await page.getByLabel(ru ? 'Операция' : 'Operation', { exact: true }).selectOption('xrd-fit');
    return page.locator('.xrd-panel');
}
test('real RMRSln branch import, provenance, Undo/Redo, APH reopening and damaged-file isolation', async ({ page }) => {
    test.skip(!process.env.APIO_XRD_WORKER_EXE, 'Requires built Rust worker');
    const p = await setup(page, true), bytes = syntheticRmrsln();
    await p.getByLabel('Open RMRSln project…', { exact: true }).setInputFiles({ name: 'Synthetic.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(bytes) });
    await expect(p.getByLabel('Project branch', { exact: true })).toBeVisible();
    expect((await saved(page)).datasets).toHaveLength(1);
    await p.getByRole('button', { name: 'Inspect branch', exact: true }).click();
    await expect(p.locator('.rmrsln-report')).toContainText('RMRSln import');
    await p.getByRole('button', { name: 'Add measurement and archived curves', exact: true }).click();
    const q = await saved(page);
    expect(q.datasets).toHaveLength(3);
    expect(q.calculations).toHaveLength(0);
    expect(q.datasets[1].points[0].errorY).toBe(1.2345678901234567);
    expect(q.series[2].visible).toBe(false);
    expect(q.extensions.rmrslnImports).toBeTruthy();
    await page.locator('.app-header').getByRole('button', { name: 'Undo', exact: true }).click();
    expect((await saved(page)).datasets).toHaveLength(1);
    await page.locator('.app-header').getByRole('button', { name: 'Redo', exact: true }).click();
    expect((await saved(page)).datasets).toEqual(q.datasets);
    await page.locator('input[type=file][accept*=".aph"]').setInputFiles({ name: 'Reopened.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(q)) });
    await page.locator('.app-header').getByRole('button', { name: 'Graph properties', exact: true }).click();
    await page.getByRole('button', { name: 'Data and results', exact: true }).click();
    await page.getByRole('treeitem', { name: /Branch α/ }).first().click();
    await expect(page.locator('.result-details .rmrsln-report')).toContainText('σ is retained');
    await page.locator('.app-header').getByRole('button', { name: 'Mathematics', exact: true }).click();
    await page.getByLabel('Operation', { exact: true }).selectOption('xrd-fit');
    await p.getByLabel('Open RMRSln project…', { exact: true }).setInputFiles({ name: 'Damaged.rmrsln', mimeType: 'application/zip', buffer: Buffer.from('bad zip') });
    await expect(p.locator('.rmrsln-import [role=alert]')).toBeVisible();
    expect((await saved(page)).datasets).toEqual(q.datasets);
});
test('cancelled branch inspection and changed branch selection never offer a stale import', async ({ page }) => {
    const p = await setup(page);
    await p.getByLabel('Open RMRSln project…', { exact: true }).setInputFiles({ name: 'Synthetic.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(syntheticRmrsln()) });
    await expect(p.getByRole('button', { name: 'Inspect branch', exact: true })).toBeVisible();
    await page.evaluate(() => Reflect.get(window, 'xrdTest').gate = true);
    await p.getByRole('button', { name: 'Inspect branch', exact: true }).click();
    await expect(p.locator('.rmrsln-import [role=status]')).toBeVisible();
    await expect(p.getByLabel('Open TXT / RASX…', { exact: true })).toBeDisabled();
    await p.locator('.rmrsln-import').getByRole('button', { name: 'Cancel', exact: true }).click();
    await page.evaluate(() => Reflect.get(window, 'xrdTest').gate = false);
    await expect(p.getByRole('button', { name: 'Add measurement and archived curves', exact: true })).toHaveCount(0);
    expect((await saved(page)).datasets).toHaveLength(1);
});
for (const language of ['ru', 'en'])
    for (const theme of ['light', 'dark'])
        test(`${language} ${theme} branch report fits a narrow panel`, async ({ page }, info) => {
            await page.setViewportSize({ width: 1024, height: 768 });
            const ru = language === 'ru', p = await setup(page, false, ru, false, theme);
            await p.getByLabel(ru ? 'Открыть проект RMRSln…' : 'Open RMRSln project…', { exact: true }).setInputFiles({ name: 'Synthetic.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(syntheticRmrsln()) });
            await p.getByRole('button', { name: ru ? 'Просмотреть ветвь' : 'Inspect branch', exact: true }).click();
            await expect(p.locator('.rmrsln-report')).toBeVisible();
            await p.locator('.rmrsln-report').scrollIntoViewIfNeeded();
            expect(await p.evaluate(e => e.scrollWidth <= e.clientWidth)).toBe(true);
            await page.screenshot({ path: info.outputPath(`rmrsln-${language}-${theme}.png`) });
        });


test('an archived measurement opens as an explicit editable APIO draft without computing', async ({ page }) => {
    const p = await setup(page);
    await p.getByLabel('Open RMRSln project…', { exact: true }).setInputFiles({ name: 'Synthetic.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(syntheticRmrsln()) });
    await p.getByRole('button', { name: 'Inspect branch', exact: true }).click();
    await p.getByRole('button', { name: 'Add measurement and archived curves', exact: true }).click();
    const before = await saved(page);
    const useDraft = p.getByRole('button', { name: 'Use as APIO draft', exact: true });
    await expect(useDraft).toBeVisible();
    await useDraft.click();
    await expect(p.getByLabel('From 2θ, °', { exact: true })).toHaveValue('10');
    await expect(p.getByLabel('To 2θ, °', { exact: true })).toHaveValue('13.9');
    await expect(p.getByLabel('Confirm 2θ / intensity assignment', { exact: true })).not.toBeChecked();
    await expect(p.getByLabel('Wavelength λ₁, Å', { exact: true })).toHaveValue('0');
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests.length)).toBe(0);
    const after = await saved(page);
    expect(after.calculations).toHaveLength(0);
    expect(after.datasets).toEqual(before.datasets);
    expect(after.extensions.rmrslnImports).toEqual(before.extensions.rmrslnImports);
});


test('loads all five archived CuKa_5 lines into an unconfirmed Pawley draft', async ({ page }) => {
    test.skip(!process.env.APIO_XRD_WORKER_EXE, 'Requires built Rust worker');
    const p = await setup(page, true);
    await p.getByLabel('Open RMRSln project…', { exact: true }).setInputFiles({ name: 'Synthetic.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(syntheticRmrsln(true)) });
    await p.getByRole('button', { name: 'Inspect branch', exact: true }).click();
    await p.getByRole('button', { name: 'Add measurement and archived curves', exact: true }).click();
    await expect(p.getByText('Radiation lines (Pawley draft)', { exact: true })).toBeVisible();
    await p.getByRole('button', { name: 'Use as APIO draft', exact: true }).click();
    await expect(p.getByLabel('Analysis method', { exact: true })).toHaveValue('pawley');
    for (const [i, wavelength] of [1.53, 1.55, 1.54, 1.57, 1.56].entries()) {
        await expect(p.getByLabel(`Wavelength ${i + 1}, Å`, { exact: true })).toHaveValue(String(wavelength));
        await expect(p.getByLabel(`Relative intensity ${i + 1}`, { exact: true })).toHaveValue(String(i + 1));
    }
    await expect(p.getByLabel('Confirm 2θ / intensity assignment', { exact: true })).not.toBeChecked();
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests.length)).toBe(0);
    await p.getByLabel('Analysis method', { exact: true }).selectOption('le-bail');
    await expect(p.getByLabel('Wavelength 5, Å', { exact: true })).toHaveValue('1.56');
    await p.getByLabel('Analysis method', { exact: true }).selectOption('structural');
    await expect(p.getByLabel('Wavelength λ₁, Å', { exact: true })).toHaveValue('0');
});

test('chooses a matching archived cell explicitly and saves a reversible Pawley recipe', async ({ page }) => {
    test.skip(!process.env.APIO_XRD_WORKER_EXE, 'Requires built Rust worker');
    const p = await setup(page, true, false, true);
    await p.locator('input[accept=".rmrsln"]').setInputFiles({ name: 'Cells.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(syntheticRmrsln(true, true)) });
    await p.getByRole('button', { name: 'Inspect branch', exact: true }).click();
    await p.getByRole('button', { name: 'Add measurement and archived curves', exact: true }).click();
    const before = await saved(page);
    await p.getByRole('button', { name: 'Use as APIO draft', exact: true }).click();
    const cif = [
        'data_Cubic', "_space_group_name_H-M_alt 'P 1'", '_space_group_IT_number 1',
        '_cell_length_a 5', '_cell_length_b 5', '_cell_length_c 5',
        '_cell_angle_alpha 90', '_cell_angle_beta 90', '_cell_angle_gamma 90',
        "loop_", "_space_group_symop_operation_xyz", "'x, y, z'", "loop_", "_atom_site_label", "_atom_site_type_symbol", "_atom_site_fract_x", "_atom_site_fract_y", "_atom_site_fract_z", "Si1 Si 0 0 0", '',
    ].join('\n');
    const picker = p.getByLabel('Unit cell for the fit: Cubic', { exact: true });
    const add = p.locator('input[accept=".cif"]');
    await add.setInputFiles({ name: 'Wrong.cif', mimeType: 'text/plain', buffer: Buffer.from(cif) });
    await expect(p.getByLabel('Unit cell for the fit: Wrong', { exact: true })).toHaveCount(0);
    await p.getByRole('button', { name: 'Remove phase: Wrong', exact: true }).click();
    await add.setInputFiles({ name: 'Cubic.cif', mimeType: 'text/plain', buffer: Buffer.from(cif) });
    await expect(picker).toHaveValue('original');
    await picker.selectOption('refined');
    await expect(p.getByText(/CIF file is unchanged/)).toBeVisible();
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').requests.length)).toBe(0);
    await p.getByRole('checkbox', { name: /Confirm 2/ }).check();
    await p.getByRole('button', { name: analysisRunLabel, exact: true }).click();
    await p.getByRole('button', { name: 'Add result', exact: true }).click({timeout:8000});
    const graph = await saved(page), calc = graph.calculations[0];
    expect(calc.data!.xrd!.decomposition!.phases[0].cell.a).toBe(5.2);
    expect(graph.datasets.slice(0, before.datasets.length)).toEqual(before.datasets);
    expect(graph.extensions.rmrslnImports).toEqual(before.extensions.rmrslnImports);
    await page.locator('input[type=file][accept*=".aph"]').setInputFiles({ name: 'SavedCells.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(graph)) });
    await page.locator('.app-header').getByRole('button', { name: 'Graph properties', exact: true }).click();
    await page.getByRole('button', { name: 'Data and results', exact: true }).click();
    await page.getByRole('treeitem', { name: /Full-profile diffraction/ }).first().click();
    await page.locator('.result-details').getByRole('button', { name: 'Edit processing parameters', exact: true }).click();
    await expect(picker).toHaveValue('refined');
    await picker.selectOption('original');
    await p.getByRole('button', { name: analysisRunLabel, exact: true }).click();
    await p.getByRole('button', { name: 'Apply', exact: true }).click({timeout:8000});
    expect((await saved(page)).calculations[0].data!.xrd!.decomposition!.phases[0].cell.a).toBe(5);
});
