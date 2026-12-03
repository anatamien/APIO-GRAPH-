import {analysisRunLabel} from './helpers';
import {test,expect} from '@playwright/test';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {makeDiagramTable,tableObject} from '../../src/domain/diagramTable';

test.beforeEach(async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
});

test('recovery decision is named, retains keyboard focus and preserves the recovery on Escape',async({page})=>{
 const {project}=xrdFixture(),recovery=JSON.stringify({text:JSON.stringify(project),path:null});
 await page.evaluate(value=>localStorage.setItem('apio-graph.recovery.v1',value),recovery);await page.reload();
 const dialog=page.getByRole('dialog');await expect(dialog).toBeVisible();
 const message=await dialog.locator('p').innerText();await expect(dialog).toHaveAccessibleName(message);
 const buttons=dialog.getByRole('button');await expect(buttons.first()).toBeFocused();
 await page.keyboard.press('Shift+Tab');await expect(buttons.last()).toBeFocused();
 await page.keyboard.press('Tab');await expect(buttons.first()).toBeFocused();
 await page.keyboard.press('Escape');await expect(dialog).toBeVisible();
 expect(await page.evaluate(()=>localStorage.getItem('apio-graph.recovery.v1'))).toBe(recovery);
 await buttons.first().click();await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','80');
});

test('diffraction file actions are keyboard accessible and show desktop availability',async({page})=>{
 const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
 await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
 const panel=page.locator('.xrd-panel');
 await expect(panel.getByRole('button',{name:'Open TXT / RASX…',exact:true})).toBeDisabled();
 const add=panel.getByRole('button',{name:'Add CIF…',exact:true});
 await expect(add).toBeEnabled();await add.focus();
 const chooser=page.waitForEvent('filechooser');await page.keyboard.press('Enter');
 await (await chooser).setFiles({name:'Keyboard.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await expect(panel.getByRole('button',{name:'Remove phase: Keyboard',exact:true})).toBeVisible();
});

test('default black uncertainty bars remain readable in True Black',async({page})=>{
 const {project}=xrdFixture();project.series[0].errorBars={x:false,y:true,capSizePt:3,widthPt:.8,color:'#000000'};
 await page.locator('input[type=file]').setInputFiles({name:'Uncertainty.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('.app-header').getByRole('button',{name:'Settings',exact:true}).click();await page.getByLabel('Theme',{exact:true}).selectOption('dark');
 await expect(page.locator('html')).toHaveAttribute('data-theme','dark');
 await page.getByRole('region',{name:'Settings',exact:true}).getByRole('button',{name:'Close',exact:true}).click();
 const bars=page.locator('[data-error-bars] path').first();await expect(bars).toBeAttached();
 const ink=await page.locator('[data-target="axis:x"] path[stroke="currentColor"]').first().evaluate(el=>getComputedStyle(el).stroke);
 expect(await bars.evaluate(el=>getComputedStyle(el).stroke)).toBe(ink);
});

test('a short wide table keeps every preview row visible without overlapping hit targets',async({page})=>{
 const {project}=xrdFixture();project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.3}],makeDiagramTable(3,4))];
 await page.locator('input[type=file]').setInputFiles({name:'Table.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('[data-table-cell="0"] rect').dblclick({position:{x:15,y:15}});await page.keyboard.press('Escape');
 const grid=page.getByRole('grid',{name:'Diagram table',exact:true});await expect(grid).toBeVisible();
 expect(await grid.evaluate(el=>el.scrollHeight-el.clientHeight)).toBeLessThanOrEqual(1);
 const first=(await grid.getByRole('gridcell',{name:'1:1',exact:true}).boundingBox())!,next=(await grid.getByRole('gridcell',{name:'2:1',exact:true}).boundingBox())!;
 expect(first.y+first.height).toBeLessThanOrEqual(next.y);
});

test('renaming a large diffraction preview reuses numerical buffers',async({page})=>{
 test.setTimeout(120000);
 const {project}=xrdFixture();
 project.datasets[0].points=Array.from({length:120000},(_,i)=>({id:`00000000-0000-4000-8000-${i.toString(16).padStart(12,'0')}`,x:10+i*.0004,y:50+Math.sin(i/800),errorY:2}));
 await page.locator('input[type=file]').setInputFiles({name:'Dense.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await installXrdBridge(page);
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
 const panel=page.locator('.xrd-panel');
 await panel.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await panel.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await panel.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
 await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(panel.getByRole('button',{name:'Add result',exact:true})).toBeVisible();
 const originalPath=await panel.locator('.analysis-preview').innerHTML();
 await page.evaluate(()=>{
  const original=Array.from;let copies=0;
  Array.from=((...args:unknown[])=>{const a=args[0];if(ArrayBuffer.isView(a)&&'length' in a&&Number(a.length)>=100000)copies++;return Reflect.apply(original,Array,args)}) as typeof Array.from;
  Object.assign(window,{largePreviewCopies:()=>copies});
 });
 const name=panel.getByLabel('Name',{exact:true});await name.fill('');await name.pressSequentially('Reviewed fit');
 expect(await page.evaluate(()=>Reflect.get(window,'largePreviewCopies')())).toBe(0);
 expect(await panel.locator('.analysis-preview').innerHTML()).toBe(originalPath);
 expect(await page.evaluate(()=>Reflect.get(window,'xrdTest').requests.filter((r:{action:string})=>r.action==='fit').length)).toBe(1);
});
