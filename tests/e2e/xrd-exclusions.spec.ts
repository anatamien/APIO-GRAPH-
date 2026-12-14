import {test,expect,type Page} from '@playwright/test';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {analysisRunLabel} from './helpers';
import type {ProjectDocument} from '../../src/domain/model';

async function prepare(page:Page,language='en'){
 await page.goto('/');const {project}=xrdFixture();project.viewport={xMin:10,xMax:17.9,yMin:48,yMax:52};
 await page.locator('input[type=file]').setInputFiles({name:'Exclusions.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});await installXrdBridge(page);
 const en=language==='en';
 await page.locator('.app-header').getByRole('button',{name:en?'Mathematics':'Математика',exact:true}).click();await page.getByLabel(en?'Operation':'Операция',{exact:true}).selectOption('xrd-fit');
 const p=page.locator('.xrd-panel');await p.getByLabel(en?'Add CIF…':'Добавить CIF…',{exact:true}).setInputFiles({name:'Reference.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await p.getByLabel(en?'Wavelength λ₁, Å':'Длина волны λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel(en?'Confirm 2θ / intensity assignment':'Подтверждаю назначение 2θ / интенсивность',{exact:true}).check();
 await p.getByText(en?'Excluded intervals':'Исключаемые диапазоны',{exact:true}).click();return {p,project};
}
async function add(page:Page,a:string,b:string){const panel=page.locator('.xrd-exclusions');await panel.getByLabel('From, °',{exact:true}).fill(a);await panel.getByLabel('To, °',{exact:true}).fill(b);await panel.getByRole('button',{name:'Exclude interval',exact:true}).click();}
async function save(page:Page):Promise<ProjectDocument>{
 await page.evaluate(()=>Reflect.get(window,'xrdTest').saved=[]);await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
 return page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);
}
test.beforeEach(async({page})=>page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'}))));

test('exclusions normalize visibly, survive apply/save/Undo and keep every original point',async({page})=>{
 const {p,project}=await prepare(page);await add(page,'12','13');await add(page,'12.5','14');
 await expect(p.getByLabel('Control individual parameters',{exact:true})).toBeChecked();await expect(p.getByLabel('Control individual parameters',{exact:true})).toBeDisabled();
 await expect(p.locator('.xrd-exclusion-list button')).toHaveCount(1);await expect(p.locator('.xrd-exclusions')).toContainText('21');
 await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(p.locator('[data-excluded-range]')).toHaveCount(1);await expect(p.locator('.xrd-report')).toContainText('Excluded');
 await p.getByRole('button',{name:'Add result',exact:true}).click();const saved=await save(page);
 expect(saved.schemaVersion).toBe('1.7.0');expect(saved.calculations[0].parameters.settings).toMatchObject({excluded_ranges:[[12,14]]});expect(saved.calculations[0].data?.xrd?.exclusions).toMatchObject({included_count:59,excluded_count:21});expect(saved.datasets[0].points).toEqual(project.datasets[0].points);
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect((await save(page)).calculations).toHaveLength(0);
 await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect((await save(page)).calculations[0].algorithmVersion).toBe(3);
 await page.locator('input[type=file]').first().setInputFiles({name:'Reopened.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});expect((await save(page)).calculations[0].data?.xrd?.exclusions).toEqual(saved.calculations[0].data?.xrd?.exclusions);
});

test('mask edits reuse CIF inspection, refuse insufficient training and cancel an active fit',async({page})=>{
 const {p}=await prepare(page);await add(page,'12','13');await expect(p.locator('.xrd-parameter').first()).toBeVisible();
 const inspections=await page.evaluate(()=>Reflect.get(window,'xrdTest').requests.filter((r:{action:string})=>r.action==='parameters').length);
 await add(page,'15','16');await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').requests.filter((r:{action:string})=>r.action==='parameters').length)).toBe(inspections);
 await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').requests.some((r:{action:string})=>r.action==='fit'))).toBe(true);
 await add(page,'10','17.9');await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=false);
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();await expect(p.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').cancelled)).toBeGreaterThan(0);
 await p.locator('.xrd-exclusion-list button').click();await expect(p.getByLabel('Control individual parameters',{exact:true})).toBeEnabled();await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeEnabled();
});

for(const language of ['ru','en'])for(const theme of ['light','dark'])for(const density of ['compact','standard'])test(`${language} ${theme} ${density} interval controls and long exact endpoints fit a narrow panel`,async({page},info)=>{
 await page.addInitScript(({theme,language,density})=>localStorage.setItem('apio.settings',JSON.stringify({language,theme,density})),{theme,language,density});const {p}=await prepare(page,language);
 await expect(page.locator('html')).toHaveAttribute('data-density',density);
 await page.setViewportSize({width:1024,height:768});const ranges=p.locator('.xrd-exclusions'),en=language==='en';
 await ranges.getByLabel(en?'From, °':'От, °',{exact:true}).fill('12.123456789012345');await ranges.getByLabel(en?'To, °':'До, °',{exact:true}).fill('13.987654321098765');await ranges.getByRole('button',{name:en?'Exclude interval':'Исключить интервал',exact:true}).click();
 await p.locator('.xrd-exclusions').scrollIntoViewIfNeeded();expect(await p.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);
 await expect(p.getByRole('button',{name:en?'Exclude interval':'Исключить интервал',exact:true})).toBeInViewport();await page.screenshot({path:info.outputPath(`exclusions-${language}-${theme}-${density}.png`)});
});
