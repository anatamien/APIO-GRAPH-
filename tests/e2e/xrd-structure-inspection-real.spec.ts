import { execFileSync } from 'node:child_process';
import { expect, test, type Page } from '@playwright/test';
import { xrdFixture } from '../fixtures/xrd';
import { installXrdBridge } from '../fixtures/xrdBridge';
import type { ProjectDocument } from '../../src/domain/model';

const body = `data_review
_cell_length_a 5
_cell_length_b 5
_cell_length_c 5
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_atom_site_label
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 0 0 0
O1 0.26 0.24 0.32
`;
const explicit = body + `loop_
_space_group_symop_operation_xyz
'x,y,z'
'-x,-y,-z'
`;
const source = xrdFixture().project;
const actions = ['inspect-structure-v1', 'preview-vesta-operations-v1', 'inspect-structure-fixed-adp-v1'];

async function open(page: Page, exe: string, sent: {action: string; cif: string}[]) {
    await page.exposeFunction('runNativeStructureInspection', (wire: { action: string; request: { cif: string } }) => {
        sent.push({ action: wire.action, cif: wire.request.cif });
        try {
            const output = execFileSync(exe, ['--apio-xrd-worker'], { input: JSON.stringify(wire),
                encoding: 'utf8', windowsHide: true, timeout: 10000 });
            const frame = output.split(/\r?\n/).find(s => s.startsWith('R'));
            return frame ? { result: frame.slice(1) } : {error: 'No native result'};
        } catch (reason) {
            const rejected = reason as { stdout?: string; message?: string };
            return {error: rejected.stdout?.trim().replace(/^E/, '') || rejected.message || 'Native process failed'};
        }
    });
    await page.addInitScript(() => localStorage.setItem('apio.settings', JSON.stringify({language:'en',theme:'light'})));
    await page.goto('/');
    await page.locator('input[type=file]').first().setInputFiles({
        name: 'Synthetic.aph', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(source)),
    });
    await installXrdBridge(page);
    await page.evaluate(nativeActions => {
        const api = Reflect.get(window, '__TAURI_INTERNALS__');
        const original = api.invoke;
        const jobs = new Map<string,{result?: string; error?: string}>();
        api.invoke = async (command: string, args: { requestId: string; request: { action: string } }, options?: unknown) => {
            const id = args?.requestId;
            if (command === 'xrd_start' && nativeActions.includes(args.request.action)) {
                jobs.set(id,await Reflect.get(window, 'runNativeStructureInspection')(args.request));
                return;
            }
            const result = jobs.get(id);
            if (command === 'xrd_poll' && result) return {status:result.error?'error':'done',stage:'inspect',error:result.error ?? null};
            if (command === 'xrd_result' && result?.result) return new TextEncoder().encode(result.result).buffer;
            if (command === 'xrd_cancel' && jobs.delete(id)) return;
            return original(command,args,options);
        };
    }, actions);
    await page.locator('.app-header').getByRole('button', {name:'Mathematics',exact:true}).click();
    await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
    return page.locator('.xrd-panel');
}

async function assertUnchanged(page: Page) {
    await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
    await expect.poll(() => page.evaluate(() => Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
    const saved = await page.evaluate(() =>
        JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);
    expect(saved.datasets).toEqual(source.datasets);
    expect(saved.calculations).toEqual(source.calculations);
}

test('desktop CIF inspector shows real symmetry, refuses inferred operations and changes no project results', async ({page}) => {
    const exe = process.env.APIO_XRD_WORKER_EXE;
    test.skip(!exe, 'Set APIO_XRD_WORKER_EXE to the native XRD worker');
    const sent: {action: string; cif: string}[] = [];
    const panel = await open(page, exe!, sent);
    await panel.locator('input[type=file][accept*=".cif"]').setInputFiles([
        {name:'Explicit.cif',mimeType:'text/plain',buffer:Buffer.from(explicit)},
        {name:'Missing.cif',mimeType:'text/plain',buffer:Buffer.from(body)},
    ]);
    await panel.getByRole('button',{name:'Inspect CIF structure: Explicit',exact:true}).click();
    const report = panel.locator('.xrd-structure-report');
    await expect(report).toBeVisible();
    await expect(report).toContainText('Listed symmetry operations');
    await expect(report).toContainText(/Fixed by symmetry/);
    await report.getByLabel('Atomic site',{exact:true}).selectOption('1');
    await expect(report).toContainText(/Local fractional directions/);
    await panel.getByRole('button',{name:'Inspect CIF structure: Missing',exact:true}).click();
    await expect(panel.locator('.xrd-structure-inspection').getByRole('alert')).toBeVisible();
    expect(sent).toEqual([explicit,body].map(cif => ({action:'inspect-structure-v1',cif})));
    await assertUnchanged(page);
});

test('VESTA preview explicitly checks a temporary CRLF copy and never replaces the source', async ({page}) => {
    const exe = process.env.APIO_XRD_WORKER_EXE;
    test.skip(!exe, 'Set APIO_XRD_WORKER_EXE to the native XRD worker');
    const sent: {action: string; cif: string}[] = [];
    const panel = await open(page, exe!, sent);
    const original = explicit.replace('data_review','data_VESTA_demo')
        .replace("'-x,-y,-z'","'-x, -y, -z+1/2t'").replaceAll('\n','\r\n');
    const derived = original.replace('+1/2t','+1/2');
    await panel.locator('input[type=file][accept*=".cif"]').setInputFiles(
        {name:'Vesta demo.cif',mimeType:'text/plain',buffer:Buffer.from(original)},
    );
    const inspect = panel.getByRole('button',{name:'Inspect CIF structure: Vesta demo',exact:true});
    await inspect.click();
    await expect(panel.locator('.xrd-structure-inspection').getByRole('alert')).toBeVisible();
    expect(sent).toEqual([{action:'inspect-structure-v1',cif:original}]);
    await panel.getByRole('button',{name:'Preview VESTA copy',exact:true}).click();
    const evidence = panel.getByRole('region',{name:'Temporary VESTA copy'});
    await expect(evidence).toContainText('Listed symmetry operations: 2');
    await expect(evidence).toContainText('Replacements: 1');
    await expect(evidence).toContainText('-x, -y, -z+1/2t');
    await panel.getByRole('button',{name:'Inspect copy',exact:true}).click();
    await expect(panel.locator('.xrd-structure-report')).toContainText('Positions after symmetry');
    expect(sent).toEqual([
        {action:'inspect-structure-v1',cif:original},
        {action:'preview-vesta-operations-v1',cif:original},
        {action:'inspect-structure-v1',cif:derived},
    ]);
    await panel.getByRole('button',{name:'Hide inspection',exact:true}).click();
    await inspect.click();
    await expect(panel.locator('.xrd-structure-inspection').getByRole('alert')).toBeVisible();
    expect(sent.at(-1)).toEqual({action:'inspect-structure-v1',cif:original});
    await assertUnchanged(page);
});

test('fixed-tensor inspection explicitly keeps the tensor separate from scalar B and changes no project results', async ({page}) => {
    const exe = process.env.APIO_XRD_WORKER_EXE;
    test.skip(!exe, 'Set APIO_XRD_WORKER_EXE to the native XRD worker');
    const sent: {action: string; cif: string}[] = [];
    const panel = await open(page, exe!, sent);
    const fixture = explicit.replace(
        'C1 0 0 0\nO1 0.26 0.24 0.32',
        '_atom_site_B_iso_or_equiv\nC1 0 0 0 0.8\nO1 0.26 0.24 0.32 ?',
    ) + `loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
O1 0.018 0.012 0.022 -0.004 0.002 0.003
`;
    await panel.locator('input[type=file][accept*=".cif"]').setInputFiles(
        {name:'Thermal model.cif',mimeType:'text/plain',buffer:Buffer.from(fixture)},
    );
    await panel.getByRole('button',{name:'Inspect CIF structure: Thermal model',exact:true}).click();
    await expect(panel.locator('.xrd-structure-inspection').getByRole('alert')).toBeVisible();
    expect(sent).toEqual([{action:'inspect-structure-v1',cif:fixture}]);
    await panel.getByRole('button',{name:'Inspect with fixed thermal tensors',exact:true}).click();
    const report = panel.locator('.xrd-structure-report');
    await expect(report).toBeVisible();
    await expect(report.getByRole('listitem').filter({hasText:'C1 (C)'})).toContainText('Biso: 0.8');
    await report.getByLabel('Atomic site',{exact:true}).selectOption('1');
    const tensor = report.getByRole('listitem').filter({hasText:'O1 (O)'});
    await expect(tensor).toContainText(/fixed/i);
    await expect(tensor).not.toContainText(/Biso:/i);
    expect(sent).toEqual([
        {action:'inspect-structure-v1',cif:fixture},
        {action:'inspect-structure-fixed-adp-v1',cif:fixture},
    ]);
    await assertUnchanged(page);
});
