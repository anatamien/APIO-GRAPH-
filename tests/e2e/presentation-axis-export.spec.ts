import { test, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { addPairs, createProject, makeObject } from '../../src/domain/model';

for (const width of [520, 900]) test(`Presentation exports a rotated 18 pt Y title at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 520 });
    await page.addInitScript(() => localStorage.setItem('apio.settings', JSON.stringify({ language: 'en', theme: 'dark', density: 'standard' })));
    const project = addPairs(createProject(), [{ x: 1, y: 2 }, { x: 2, y: 4 }, { x: 3, y: 9 }], 'Measurements');
    project.axes.x.label = 'Temperature';
    project.axes.x.unit = 'K';
    const load = async () => {
        await page.goto('/');
        await page.locator('input[type=file]').first().setInputFiles({ name: 'Chart.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(project)) });
        await expect(page.locator('[data-series]')).toHaveCount(1);
    };
    const header = page.locator('.app-header');
    const format = page.locator('.export-panel');
    const prepareExport = async () => {
        await header.getByRole('button', { name: 'Export', exact: true }).click();
        await format.getByLabel('Format', { exact: true }).selectOption('svg');
        const fallback = format.getByLabel('Continue with the system monospace font', { exact: true });
        if (await fallback.count()) await fallback.check();
    };

    await load();
    await expect(page.locator('[data-axis-label=y]')).toHaveAttribute('transform', /^translate\(17 /);
    await header.getByRole('button', { name: 'Graph properties', exact: true }).click();
    const editor = page.locator('.scientific-style-editor');
    await editor.locator('summary').first().click();
    await editor.getByLabel('Preset', { exact: true }).selectOption('builtin:3');
    await editor.getByRole('button', { name: 'Apply', exact: true }).click();
    await expect(page.locator('[data-axis-label=y]')).toHaveAttribute('font-size', '24');
    await prepareExport();
    const downloaded = page.waitForEvent('download', { timeout: 5000 });
    await format.getByRole('button', { name: 'Save image', exact: true }).click();
    const svg = await readFile((await (await downloaded).path())!, 'utf8');
    expect(svg).toMatch(/data-axis-label="y"[^>]*font-size="24">Y<\/text>/);

    project.axes.y.label = 'Genuinely overlong Y title '.repeat(16);
    project.objects.push(makeObject('text', [{ mode: 'page', pageX: .997, pageY: .3 }], 'Explicit out-of-page label'));
    await load();
    await prepareExport();
    await format.getByRole('button', { name: 'Save image', exact: true }).click();
    await expect(format.getByRole('alert')).toContainText('Genuinely overlong Y title');
    await expect(format.getByRole('alert')).toContainText('Explicit out-of-page label');
});