import {test,expect,type Page} from '@playwright/test';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {analysisRunLabel} from './helpers';
import {downloadedGraph} from './projectDownload';
import type {ProjectDocument} from '../../src/domain/model';

async function prepare(page:Page,language='en'){
 const ru=language==='ru';
 await page.goto('/');const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await installXrdBridge(page);await page.locator('.app-header').getByRole('button',{name:ru?'Математика':'Mathematics',exact:true}).click();
 await page.getByLabel(ru?'Операция':'Operation',{exact:true}).selectOption('xrd-fit');const p=page.locator('.xrd-panel');
 await p.getByLabel(ru?'Добавить CIF…':'Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await p.getByLabel(ru?'Длина волны λ₁, Å':'Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel(ru?'Подтверждаю назначение 2θ / интенсивность':'Confirm 2θ / intensity assignment',{exact:true}).check();
 return p;
}
async function save(page:Page):Promise<ProjectDocument>{
 await page.evaluate(()=>Reflect.get(window,'xrdTest').saved=[]);await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
 return downloadedGraph(Uint8Array.from(await page.evaluate(()=>Reflect.get(window,'xrdTest').saved as number[])));
}
test.beforeEach(async({page})=>{await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})))});

test('explicit parameter controls, report, Undo and saved reopening retain engine choice',async({page})=>{
 const p=await prepare(page);await p.getByText('Parameter control',{exact:true}).click();await p.getByLabel('Control individual parameters',{exact:true}).check();
 const cell=p.locator('.xrd-parameter').filter({has:page.getByLabel('a=b=c, Å',{exact:true})});
 await expect(cell).toBeVisible();await cell.getByRole('radio',{name:'Fixed',exact:true}).click();
 await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(p).toContainText('Stopping condition');await p.getByRole('button',{name:'Add result',exact:true}).click();
 const saved=await save(page);expect(saved.schemaVersion).toBe('1.6.0');expect(saved.calculations[0].parameters.refinement).toMatchObject({algorithm:'bounded-lm-v1',overrides:[expect.objectContaining({refine:false,value:5})]});
 await p.getByRole('button',{name:'Close',exact:true}).click();await expect(p).toHaveCount(0);await expect(page.getByRole('dialog',{name:'Close and discard the current diffraction setup?'})).toHaveCount(0);
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect((await save(page)).calculations).toHaveLength(0);
 await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect((await save(page)).calculations[0].data?.xrd?.refinement).toBeTruthy();
 await page.locator('input[type=file]').first().setInputFiles({name:'Reopened.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});
 expect((await save(page)).calculations[0].parameters.refinement).toEqual(saved.calculations[0].parameters.refinement);
});

test('scan import waits for a delayed parameter inspection to release the native process',async({page})=>{
 const p=await prepare(page);await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);
 await p.getByText('Parameter control',{exact:true}).click();await p.getByLabel('Control individual parameters',{exact:true}).check();
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').requests.filter((r:{action:string})=>r.action==='parameters').length)).toBeGreaterThan(0);
 const input=p.getByLabel('Open TXT / RASX…',{exact:true});await expect(input).toBeDisabled();
 await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=false);await expect(input).toBeEnabled();
 await input.setInputFiles({name:'New.txt',mimeType:'text/plain',buffer:Buffer.from('synthetic transport fixture')});
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').requests.some((r:{action:string})=>r.action==='read'))).toBe(true);
 await expect(p.getByLabel('Source series',{exact:true}).locator('option')).toHaveCount(2);
});

test('changing global settings during a fit waits for cancellation before inspecting again',async({page})=>{
 const p=await prepare(page);await p.getByText('Parameter control',{exact:true}).click();await p.getByLabel('Control individual parameters',{exact:true}).check();
 await expect(p.getByLabel('a=b=c, Å',{exact:true})).toBeVisible();
 await page.evaluate(()=>{
  const state=Reflect.get(window,'xrdTest'),bridge=Reflect.get(window,'__TAURI_INTERNALS__'),original=bridge.invoke;
  let owner:string|undefined;state.gate=true;state.holdRelease=true;
  bridge.invoke=async(command:string,args:{requestId:string},options?:unknown)=>{
   if(command==='xrd_start'){if(owner)throw new Error('XRD_BUSY');owner=args.requestId;}
   if(command==='xrd_cancel'&&owner===args.requestId){while(state.holdRelease)await new Promise(resolve=>setTimeout(resolve,10));owner=undefined;}
   return original(command,args,options);
  };
 });
 await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').requests.some((r:{action:string})=>r.action==='fit'))).toBe(true);
 await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5407');
 await page.evaluate(()=>{const state=Reflect.get(window,'xrdTest');state.holdRelease=false;state.gate=false;});
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeEnabled();
 await expect(p).not.toContainText('XRD_BUSY');
 expect(await page.evaluate(()=>Reflect.get(window,'xrdTest').requests.filter((r:{action:string})=>r.action==='fit').length)).toBe(1);
});

for(const theme of ['light','dark'])for(const language of ['ru','en'])for(const density of ['compact','standard'])test(`${theme} ${language} ${density} controlled refinement fits a narrow panel and never auto-runs a fit`,async({page},info)=>{
 await page.addInitScript(settings=>localStorage.setItem('apio.settings',JSON.stringify(settings)),{language,theme,density});
 const p=await prepare(page,language);await page.setViewportSize({width:1024,height:768});
 await p.getByText(language==='ru'?'Управление параметрами':'Parameter control',{exact:true}).click();await p.getByLabel(language==='ru'?'Управлять отдельными параметрами':'Control individual parameters',{exact:true}).check();
 await expect(p.locator('.xrd-parameter').first()).toBeVisible();
 expect(await p.locator('.xrd-parameter .segments button').evaluateAll(buttons=>buttons.every(button=>button.scrollWidth<=button.clientWidth))).toBe(true);
 await p.locator('.xrd-refinement-controls').scrollIntoViewIfNeeded();
 await expect(p.getByLabel(language==='ru'?'Сдвиг 2θ, °':'2θ zero, °',{exact:true})).toBeInViewport();
 expect(await p.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);
 const requests=await page.evaluate(()=>Reflect.get(window,'xrdTest').requests as {action:string}[]);expect(requests.some(r=>r.action==='parameters')).toBe(true);expect(requests.some(r=>r.action==='fit')).toBe(false);
 await page.screenshot({path:info.outputPath(`controlled-${theme}-${language}-${density}.png`)});
});
