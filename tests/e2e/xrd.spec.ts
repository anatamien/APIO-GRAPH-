import {analysisRunLabel} from './helpers';
import {test,expect,type Page} from '@playwright/test';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import type {ProjectDocument} from '../../src/domain/model';
import {applyXrdFit} from '../../src/features/analysis/xrd/operations';
import {addCalculation,calculatePreview} from '../../src/features/analysis/operations';
async function load(page:Page){const {project}=xrdFixture();await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});return project;}
async function panel(page:Page){await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');return page.locator('.xrd-panel');}
async function prepare(page:Page){const p=await panel(page);await p.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();return p;}
async function save(page:Page):Promise<ProjectDocument>{if(await page.getByRole('alertdialog').count()){await page.getByRole('alertdialog').locator('summary').click();throw new Error(await page.getByRole('alertdialog').innerText());}await page.evaluate(()=>Reflect.get(window,'xrdTest').saved=[]);await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length as number)).toBeGreaterThan(0);return page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);}
test.beforeEach(async({page})=>{await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})))});
test('full-profile preview, apply, Undo/Redo, APH reopen and editable parameters retain every original point',async({page})=>{
 const source=await load(page);await installXrdBridge(page);const p=await prepare(page);await p.getByLabel('Also run WPD',{exact:true}).check();await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(p.getByRole('button',{name:'Add result',exact:true})).toBeVisible();expect((await save(page)).calculations).toHaveLength(0);
 await p.getByRole('button',{name:'Add result',exact:true}).click();let saved=await save(page);expect(saved.schemaVersion).toBe('1.5.0');expect(saved.datasets[0].points).toEqual(source.datasets[0].points);expect(saved.calculations.filter(c=>c.kind==='xrd-output')).toHaveLength(5);expect(saved.calculations[0].data?.xrd?.wpd?.reflections).toHaveLength(1);
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect((await save(page)).calculations).toHaveLength(0);await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();saved=await save(page);
 await page.locator('input[type=file]').first().setInputFiles({name:'Reopened.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});await expect(page.locator('[data-series]')).toHaveCount(saved.series.filter(s=>s.visible).length);
 await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();const tree=page.getByRole('treeitem',{name:/Full-profile diffraction/}).first();await tree.click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();await expect(page.locator('.xrd-panel')).toBeVisible();await page.getByLabel('To 2θ, °',{exact:true}).fill('17');await page.locator('.xrd-panel').getByRole('button',{name:analysisRunLabel,exact:true}).click();await page.locator('.xrd-panel').getByRole('button',{name:'Apply',exact:true}).click();const changed=await save(page);expect(changed.datasets[1].points.length).toBeLessThan(saved.datasets[1].points.length);expect(changed.datasets[1].points[0].id).toBe(saved.datasets[1].points[0].id);
 const originalEnd=(saved.calculations.find(c=>c.kind==='xrd-fit')!.parameters.settings as {max_angle:number}).max_angle;
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();
 const end=page.locator('.xrd-panel').getByLabel('To 2θ, °',{exact:true});
 await expect(end).toHaveValue(String(originalEnd));
 await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();
 await expect(end).toHaveValue('17');

});
test('cancellation and failed native calculations retain the original graph without partial results',async({page})=>{
 await load(page);await installXrdBridge(page);const p=await prepare(page);await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(p.getByRole('status')).toBeVisible();await p.getByRole('button',{name:'Cancel',exact:true}).click();await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=false);await expect(p.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);expect((await save(page)).calculations).toHaveLength(0);await page.evaluate(()=>Reflect.get(window,'xrdTest').error='XRD_CIF: invalid test structure');await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(p.getByRole('alert')).toContainText('Could not read the CIF structure');expect((await save(page)).calculations).toHaveLength(0);
});
test('native diffraction file import retains statistical uncertainty and header wavelengths',async({page})=>{
 await load(page);await installXrdBridge(page);const p=await panel(page);await p.getByLabel('Open TXT / RASX…',{exact:true}).setInputFiles({name:'Synthetic.rasx',mimeType:'application/zip',buffer:Buffer.from('transport fixture')});await expect(p.getByLabel('Wavelength λ₁, Å',{exact:true})).toHaveValue('1.5406');const saved=await save(page);expect(saved.datasets).toHaveLength(2);expect(saved.datasets[1].points.every(p=>p.errorY!==undefined&&p.errorY>0)).toBe(true);expect(saved.extensions.diffractionRadiation).toBeTruthy();
});
for(const theme of ['light','dark'])test(`${theme} full-profile settings stay within a narrow window and browser-only mode never pretends to calculate`,async({page},info)=>{
 await page.addInitScript(theme=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme})),theme);await load(page);await page.setViewportSize({width:760,height:650});const p=await panel(page);await expect(p).toContainText('Calculation is available in the desktop app.');await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();expect(await p.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);await page.screenshot({path:info.outputPath(`xrd-${theme}.png`)});
});

for(const fail of [false,true])test(`mixed Rust/JS dependency recalculation is atomic, undoable and propagates ${fail?'failure':'updated measurements'}`,async({page})=>{
 const fixture=xrdFixture();let project=applyXrdFit(fixture.project,fixture.project.series[0].id,fixture.parameters,fixture.result,'Refinement');const master=project.calculations[0],series=project.series[1];project=addCalculation(project,series.id,'statistics',{},calculatePreview('statistics',project.datasets[1].points,{}),'Fit statistics');
 await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Native.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});await installXrdBridge(page);
 await page.locator('.app-header').getByRole('button',{name:'Data table',exact:true}).click();const table=page.locator('.data-panel');await table.getByLabel('Series / dataset',{exact:true}).selectOption(fixture.project.series[0].id);await table.getByRole('button',{name:'Y 1: 50',exact:true}).dblclick();await table.getByLabel('Y 1',{exact:true}).fill('80');await table.getByLabel('Y 1',{exact:true}).press('Enter');
 const outdated=await save(page);expect(outdated.calculations.every(c=>c.status==='outdated')).toBe(true);
 await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();
 if(fail)await page.evaluate(()=>Reflect.get(window,'xrdTest').error='XRD_CIF: intentionally failed transport fixture');else await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);
 await page.getByRole('button',{name:'Recalculate outdated',exact:true}).click();
 if(!fail){await expect(page.locator('.data-results-panel').getByRole('status')).toBeVisible();const chart=page.getByTestId('chart'),box=await chart.boundingBox();await page.mouse.move(box!.x+180,box!.y+210);await page.mouse.down({button:'middle'});await page.mouse.move(box!.x+220,box!.y+240);await page.mouse.up({button:'middle'});await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=false);}
 await expect(page.locator('.data-results-panel').getByRole('status')).toHaveCount(0);const updated=await save(page);expect(updated.calculations.every(c=>c.status===(fail?'invalid':'valid'))).toBe(true);expect(updated.datasets[0].points[0].y).toBe(80);
 if(fail)expect(updated.datasets[1].points).toEqual(outdated.datasets[1].points);else{expect(updated.datasets[1].points[0].y).toBeCloseTo(79.9);expect(updated.calculations.find(c=>c.id===master.id)!.data?.xrd).toBeTruthy();expect(Number(updated.calculations.at(-1)!.summary.meanY)).toBeCloseTo(Number(project.calculations.at(-1)!.summary.meanY)+30/80,8);}
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect((await save(page)).calculations.every(c=>c.status==='outdated')).toBe(true);await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect((await save(page)).calculations.every(c=>c.status===(fail?'invalid':'valid'))).toBe(true);
});

test('a zero-contribution candidate is clearly marked in the diffraction report',async({page})=>{
 await load(page);await installXrdBridge(page);const p=await prepare(page);
 await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);
 await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();
 await expect(p.getByRole('status')).toBeVisible();
 await page.evaluate(()=>{
  const state=Reflect.get(window,'xrdTest');
  const phase=state.result.phases[0];
  phase.active=false;phase.weight_pct=0;phase.weight_sigma_pp=null;
  state.result.contributions[0].values.fill(0);
  state.gate=false;
 });
 const report=p.locator('.xrd-report');
 await expect(report.getByText('Cubic · No contribution in this fit',{exact:true})).toBeVisible();
});
