import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { rmrslnFixture, syntheticRmrsln } from '../fixtures/rmrsln';
import { xrdFixture } from '../fixtures/xrd';
import { installXrdBridge } from '../fixtures/xrdBridge';
import { readWorkspace, workspaceKind } from '../../src/features/workspace/archive';

async function setup(page: Page, real = false) {
    await page.addInitScript(() => localStorage.setItem('apio.settings', JSON.stringify({ language: 'en', theme: 'light' })));
    await page.goto('/');
    await page.locator('input[type=file]').setInputFiles({
        name: 'Existing.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(xrdFixture().project)),
    });
    await installXrdBridge(page);
    if (real) {
        const exe = process.env.APIO_XRD_WORKER_EXE!;
        await page.exposeFunction('runReplayTestWorker', (action: string, values: number[], branch: string, sha: string) => {
            const b = Buffer.from(branch, 'ascii'), archive = Buffer.from(values);
            const head = Buffer.alloc(action === 'read' ? 8 : 80);
            if (action === 'read') {
                head.write('APRM');
                head.writeUInt32LE(b.length, 4);
            } else {
                head.write('APRV');
                head.writeUInt32LE(1, 4);
                head.writeUInt32LE(b.length, 8);
                head.writeUInt32LE(archive.length, 12);
                head.write(sha, 16, 'ascii');
            }
            return new Promise((resolve, reject) => {
                const child = spawn(exe, ['--apio-xrd-worker'], { windowsHide: true }), data: Buffer[] = [];
                child.stdout.on('data', chunk => data.push(chunk));
                child.on('error', reject);
                child.stdin.on('error', reject);
                child.on('close', code => {
                    const wire = Buffer.concat(data).toString('utf8').split(/\r?\n/);
                    const row = wire.find(line => line.startsWith('R'));
                    if (code || !row) reject(new Error(wire.find(line => line.startsWith('E'))?.slice(1) ?? 'Worker error'));
                    else resolve(JSON.parse(row.slice(1)));
                });
                child.stdin.end(Buffer.concat([head, b, archive]));
            });
        });
    }

    const fixture = rmrslnFixture();
    fixture.branches.push({ id: '0/2', name: 'Alternate' });
    fixture.selected!.settings['WPPF/DoneAutoWPPFRefinement[0]'] = 'true';
    fixture.selected!.settings['WPPF/ProfileModelType[0]'] = 'PSEUDO_VOIGT';
    await page.evaluate(({ fixture, real }) => {
        const internals = Reflect.get(window, '__TAURI_INTERNALS__'), original = internals.invoke;
        const state = Reflect.get(window, 'xrdTest');
        state.replayRequests = [];
        state.staleReplay = false;
        const uploads = new Map<number, number[]>();
        internals.invoke = async (command: string, args: unknown, options?: { headers?: Record<string, string> }) => {
            if (command === 'begin_binary_transfer') {
                const id = await original(command, args, options) as number;
                uploads.set(id, []);
                return id;
            }
            if (command === 'append_binary_transfer') {
                const buffer = uploads.get(Number(options?.headers?.['x-apio-transfer']));
                if (buffer) for (const byte of args as Uint8Array) buffer.push(byte);
                return original(command, args, options);
            }
            if (command === 'abort_binary_transfer') {
                uploads.delete((args as { id: number }).id);
                return original(command, args, options);
            }
            if (command !== 'xrd_start_archive' && command !== 'xrd_start_archive_preview_v1') return original(command, args, options);
            const headers = options?.headers ?? {}, branch = headers['x-apio-branch'] ?? '';
            const preview = command === 'xrd_start_archive_preview_v1';
            const hash = headers['x-apio-archive-sha256'] ?? '';
            state.error = '';
            if (preview) state.replayRequests.push(headers);
            try {
                if (real) state.result = await Reflect.get(window, 'runReplayTestWorker')(preview ? 'preview' : 'read', (uploads.get(Number(headers['x-apio-transfer'])) ?? Array.from(args as Uint8Array)), branch, hash);
                else if (preview) {
                    const target = fixture.selected!.curves[0], n = target.x.length;
                    state.result = {
                        version: 1, method: 'archived-signed-eq17-obs-doublet-t0-v1',
                        archive_sha256: hash, branch_id: state.staleReplay ? '0/2' : branch, request_sha256: 'b'.repeat(64),
                        x_deg: target.x, archived_peaks: target.y, projected: target.y.map((y, j) => j === 0 ? -1 : y - 0.1),
                        weighted_rel_pct: 12.5, max_abs_error: 13, max_point_index: 0, points: n, rows: 4,
                        negative_eta_rows: 1, out_of_domain_eta_rows: 1, zero_area_rows: 0, outside_grid_rows: 0,
                        negative_points: 1, negative_line_terms: 2,
                    };
                } else state.result = { ...fixture, selected: branch === fixture.selected!.id ? fixture.selected : null };
            } catch (e) {
                state.error = e instanceof Error ? e.message : String(e);
            }
            return null;
        };
    }, { fixture, real });

    await page.locator('.app-header').getByRole('button', { name: 'Mathematics', exact: true }).click();
    await page.getByLabel('Operation', { exact: true }).selectOption('xrd-fit');
    return page.locator('.rmrsln-import');
}

async function currentProject(page: Page) {
    await page.evaluate(() => Reflect.get(window, 'xrdTest').saved = []);
    await page.locator('.app-header').getByRole('button', { name: 'Save', exact: true }).click();
    await expect.poll(() => page.evaluate(() => Reflect.get(window, 'xrdTest').saved.length)).toBeGreaterThan(0);
    const bytes = Uint8Array.from(await page.evaluate(() => Reflect.get(window, 'xrdTest').saved as number[]));
    if (workspaceKind(bytes)) {
        const archive = await readWorkspace(bytes);
        return archive.graph(archive.manifest.activeId!);
    }
    return JSON.parse(new TextDecoder().decode(bytes));
}

test('archive comparison rejects a stale result and never adds datasets or calculations', async ({ page }) => {
    const panel = await setup(page);
    await panel.locator('input[type=file]').setInputFiles({ name: 'Wpd.rmrsln', mimeType: 'application/zip', buffer: Buffer.from(syntheticRmrsln()) });
    await panel.getByRole('button', { name: 'Inspect branch' }).click();
    await expect(panel.getByRole('button', { name: 'Compare archived curve' })).toBeVisible();
    const before = await currentProject(page);
    await page.evaluate(() => Reflect.get(window, 'xrdTest').staleReplay = true);
    await panel.getByRole('button', { name: 'Compare archived curve' }).click();
    await expect(panel.getByRole('alert')).toContainText('does not match');
    await expect(panel.getByRole('region', { name: 'Archived WPD peaks' })).toHaveCount(0);
    await page.evaluate(() => Reflect.get(window, 'xrdTest').staleReplay = false);
    await panel.getByRole('button', { name: 'Compare archived curve' }).click();
    await expect(panel.getByRole('region', { name: 'Archived WPD peaks' })).toBeVisible();
    await expect(panel.getByRole('img', { name: 'Archived and replayed peaks' })).toBeVisible();
    const after = await currentProject(page);
    expect(after.datasets).toEqual(before.datasets);
    expect(after.calculations).toEqual(before.calculations);
    expect(await page.evaluate(() => Reflect.get(window, 'xrdTest').replayRequests.map((v: Record<string,string>) =>
        [v['x-apio-branch'], v['x-apio-archive-sha256']]))).toEqual([['0/1', 'a'.repeat(64)], ['0/1', 'a'.repeat(64)]]);
    await panel.getByLabel('Project branch').selectOption('0/2');
    await expect(panel.getByRole('region', { name: 'Archived WPD peaks' })).toHaveCount(0);
});

test('native worker archive replay renders through the actual archive import panel', async ({ page }) => {
    test.skip(!process.env.APIO_XRD_WORKER_EXE || !process.env.APIO_REPLAY_ARCHIVE_A, 'Requires native worker and authorized local archive');
    const panel = await setup(page, true);
    await panel.locator('input[type=file]').setInputFiles({
        name: 'Local-control.rmrsln', mimeType: 'application/zip', buffer: readFileSync(process.env.APIO_REPLAY_ARCHIVE_A!),
    });
    await panel.getByLabel('Project branch').selectOption('0/1/7');
    await panel.getByRole('button', { name: 'Inspect branch' }).click();
    await panel.getByRole('button', { name: 'Compare archived curve' }).click();
    await expect(panel.getByRole('region', { name: 'Archived WPD peaks' })).toBeVisible();
    await expect(panel.getByRole('img', { name: 'Archived and replayed peaks' })).toBeVisible();
    await expect(panel.getByRole('region', { name: 'Archived WPD peaks' })).toContainText(/Weighted relative discrepancy:\s*1\.795653%/);
});