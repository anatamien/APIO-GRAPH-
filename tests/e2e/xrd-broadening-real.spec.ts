import { execFileSync } from 'node:child_process';
import { expect, test, type Page } from '@playwright/test';
import { addPairs, type ProjectDocument } from '../../src/domain/model';
import { applyCalibration } from '../../src/features/analysis/xrd/calibration/operations';
import raw from '../fixtures/broadening-raw-reference.json' with { type: 'json' };
import { installXrdBridge } from '../fixtures/xrdBridge';
import { calibrationFixture } from '../fixtures/xrdCalibration';

function syntheticProject() {
    const f = calibrationFixture();
    const calibrated = applyCalibration(f.project, f.project.series[0].id, f.parameters, f.result, 'Synthetic standard');
    const points = raw.centers_deg.flatMap((center, i) => raw.offsets_deg.map((x, j) =>
        ({ x: center + x, y: raw.profiles[i][j], errorY: raw.sigma })));
    return addPairs(calibrated, points, 'Independent synthetic scan');
}

function windows(held: number[]) {
    return raw.centers_deg.map((c, i) => [c - 1, c, c + 1, Number(held.includes(i))].join(' ')).join('\n');
}

// Only the desktop broker is simulated. The browser sends the actual client request
// and decodes the Rust result frame in its normal Web Worker.
async function open(page: Page, text: string) {
    await page.goto('/');
    await page.locator('input[type=file]').first().setInputFiles({
        name: 'Synthetic.aph', mimeType: 'application/json', buffer: Buffer.from(text),
    });
    await installXrdBridge(page);
    await page.evaluate(() => {
        const api = Reflect.get(window, '__TAURI_INTERNALS__'), original = api.invoke;
        const results = new Map<string, string>();
        api.invoke = async (command: string, args: { requestId: string; request: unknown }, options?: unknown) => {
            const id = args?.requestId;
            if (command === 'xrd_start') {
                results.set(id, await Reflect.get(window, 'runBroadeningWorker')(args.request));
                return;
            }
            if (command === 'xrd_poll' && results.has(id)) return { status: 'done', stage: 'fit', error: null };
            if (command === 'xrd_result') return new TextEncoder().encode(results.get(id)!).buffer;
            if (command === 'xrd_cancel') { results.delete(id); return; }
            return original(command, args, options);
        };
    });
}

async function save(page: Page) {
    await page.evaluate(() => { Reflect.get(window, 'xrdTest').saved = []; });
    await page.locator('.app-header').getByRole('button', { name: 'Save', exact: true }).click();
    await expect.poll(() => page.evaluate(() => Reflect.get(window, 'xrdTest').saved.length)).toBeGreaterThan(0);
    const text = await page.evaluate(() => new TextDecoder().decode(Uint8Array.from(Reflect.get(window, 'xrdTest').saved)));
    return { text, project: JSON.parse(text) as ProjectDocument };
}

test('real Rust size and strain: scalar APH, reopen, recompute, edit holdouts and undo', async ({ page }) => {
    test.setTimeout(90000);
    const exe = process.env.APIO_XRD_WORKER_EXE;
    test.skip(!exe, 'Set APIO_XRD_WORKER_EXE to the native XRD worker');
    const calls: string[] = [];
    await page.exposeFunction('runBroadeningWorker', (wire: { action: string }) => {
        const response = execFileSync(exe!, ['--apio-xrd-worker'], {
            input: JSON.stringify(wire), encoding: 'utf8', windowsHide: true, timeout: 15000,
        });
        const frame = response.split(/\r?\n/).find(s => s.startsWith('R'));
        if (!frame) throw new Error(response.split(/\r?\n/).find(s => s.startsWith('E')) ?? 'No native result');
        calls.push(wire.action);
        return frame.slice(1);
    });
    await page.addInitScript(() => localStorage.setItem('apio.settings', JSON.stringify({ language: 'en', theme: 'light' })));
    const input = syntheticProject(), standard = input.calculations[0], scan = input.datasets.at(-1)!;
    const source = input.series.find(s => s.datasetId === scan.id)!;
    const header = page.locator('.app-header'), panel = page.locator('.xrd-broadening-panel');
    const calibration = panel.getByRole('combobox', { name: 'Instrument calibration', exact: true });
    const peaks = panel.getByRole('textbox', { name: 'Peak windows', exact: true });
    const wavelength = panel.getByRole('textbox', { name: 'Wavelength, Å', exact: true });
    const match = panel.getByRole('checkbox', { name: /I confirm single-line radiation/ });
    const review = panel.getByRole('checkbox', { name: /I reviewed the isolated peaks/ });
    const preview = panel.getByRole('button', { name: 'Preview size and strain', exact: true });
    const report = panel.getByRole('region', { name: 'XRD size and strain', exact: true });
    const action = 'estimate-broadening-v1';

    await open(page, JSON.stringify(input));
    await header.getByRole('button', { name: 'Mathematics', exact: true }).click();
    await page.getByLabel('Operation', { exact: true }).selectOption('xrd-broadening');
    await panel.getByRole('combobox', { name: 'Source series', exact: true }).selectOption(source.id);
    await calibration.selectOption(standard.id);
    await panel.getByRole('textbox', { name: 'Phase', exact: true }).fill('Synthetic');
    await expect(wavelength).toHaveValue('');
    await wavelength.fill('1.5406');
    await expect(panel.getByRole('combobox', { name: 'Known σ', exact: true })).toHaveValue('dataset');
    await peaks.fill(windows(raw.holdout_indices));
    await match.check();
    await expect(preview).toBeDisabled();
    await review.check();
    await preview.click();
    await expect(report).toContainText('299.09', { timeout: 20000 });
    await expect(report).toContainText('0.0009927');
    await report.getByText(/^Peak widths/).click();
    await expect(report.getByRole('cell', { name: 'Holdout', exact: true })).toHaveCount(raw.holdout_indices.length);
    await panel.getByRole('button', { name: 'Add result', exact: true }).click();
    const saved = await save(page), calc = saved.project.calculations[1];
    expect(calls).toEqual([action]);
    expect(saved.project.schemaVersion).toBe('1.16.0');
    expect(saved.project.datasets).toEqual(input.datasets);
    expect(saved.project.series.map(s => s.id)).toEqual(input.series.map(s => s.id));
    expect(saved.project.calculations).toHaveLength(2);
    expect(calc).toMatchObject({
        kind: 'xrd-broadening', resultDatasetId: null, status: 'valid', sourceDatasetIds: [scan.id, standard.resultDatasetId],
        parameters: { calibrationId: standard.id, phaseId: 'Synthetic', heldOut: raw.holdout_indices, sigma: { kind: 'dataset' } },
        data: { xrdBroadening: {
            engine_version: 'apio-xrd-broadening-1', calibration_source_sha256: standard.data!.xrdCalibration!.source_sha256,
            held_out: raw.holdout_indices, size: { kind: 'interior', angstrom: expect.closeTo(raw.expected_size_a, 4) },
            strain: { kind: 'interior', value: expect.closeTo(raw.expected_strain, 8) },
            peaks: raw.expected_lorentz_deg.map(l => ({ lorentz_fwhm_deg: expect.closeTo(l, 7) })),
        } },
    });

    // A new document load prevents a failed import from passing on the existing in-memory result.
    await open(page, saved.text);
    await header.getByRole('button', { name: 'Graph properties', exact: true }).click();
    await page.getByRole('button', { name: 'Data and results', exact: true }).click();
    const row = page.getByRole('treeitem', { name: /XRD size and strain/ });
    await row.click();
    await expect(page.locator('.result-details').getByRole('region', { name: 'XRD size and strain' })).toContainText('299.09');
    await row.click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Recalculate', exact: true }).click();
    await expect.poll(() => calls).toEqual([action, action]);
    await expect(page.locator('.data-results-panel').getByRole('status')).toHaveCount(0);
    const recomputed = (await save(page)).project.calculations[1];
    expect(recomputed).toMatchObject({ id: calc.id, status: 'valid', data: calc.data });
    expect(recomputed.parameters.calculatedAt).not.toEqual(calc.parameters.calculatedAt);

    await page.locator('.result-details').getByRole('button', { name: 'Edit processing parameters', exact: true }).click();
    await expect(calibration).toHaveValue(standard.id);
    await expect(peaks).toHaveValue(windows(raw.holdout_indices));
    await expect(wavelength).toHaveValue('1.5406');
    const revised = [2, 6, 8];
    await peaks.fill(windows(revised));
    await expect(match).not.toBeChecked();
    await expect(review).not.toBeChecked();
    await match.check();
    await review.check();
    await preview.click();
    await panel.getByRole('button', { name: 'Apply', exact: true }).click();
    const updated = (await save(page)).project;
    expect(calls).toEqual([action, action, action]);
    expect(updated.datasets).toEqual(input.datasets);
    expect(updated.calculations).toHaveLength(2);
    expect(updated.calculations[1]).toMatchObject({
        id: calc.id, status: 'valid', resultDatasetId: null, parameters: { heldOut: revised },
        data: { xrdBroadening: { held_out: revised } },
    });
    expect(updated.calculations[1].data).not.toEqual(calc.data);
    await header.getByRole('button', { name: 'Undo', exact: true }).click();
    expect((await save(page)).project.calculations[1]).toEqual(recomputed);
});
