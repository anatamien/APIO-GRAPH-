import {readFile} from 'node:fs/promises';
import {downloadedGraph} from './projectDownload';
import {test,expect,type Page} from '@playwright/test';
import {addPairs,createProject,makeObject,type ProjectDocument} from '../../src/domain/model';
import {makeDiagramTable,pasteTable,tableObject} from '../../src/domain/diagramTable';
import peakFixture from '../fixtures/peak-fit-reference.json' with {type:'json'};
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
test.beforeEach(async({page})=>page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'}))));
const header=(page:Page,name:string)=>page.locator('.app-header').getByRole('button',{name,exact:true});
async function load(page:Page,p:ProjectDocument){await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Review.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});await expect(page.getByTestId('chart')).toBeVisible()}
const signal=()=>addPairs(createProject(),Array.from({length:41},(_,x)=>({x,y:2+Math.sin(x)})),'Measured');

test('invalid histogram input blocks both recalculation and applying the previous preview',async({page})=>{
 await load(page,signal());await header(page,'Mathematics').click();await page.getByLabel('Operation',{exact:true}).selectOption('histogram');const panel=page.locator('.histogram-panel');await panel.getByLabel('Bins',{exact:true}).selectOption('manual');const count=panel.getByLabel('Number of bins',{exact:true});await count.fill('10');await panel.getByRole('button',{name:'Build histogram',exact:true}).click();await expect(panel.getByRole('button',{name:'Open in a new tab',exact:true})).toBeVisible();await count.fill('0');await count.press('Tab');await expect(panel.getByRole('button',{name:'Build histogram',exact:true})).toBeDisabled();await expect(panel.getByRole('button',{name:'Open in a new tab',exact:true})).toBeDisabled();await count.fill('10');await count.press('Tab');await expect(panel.getByRole('button',{name:'Open in a new tab',exact:true})).toBeEnabled();await expect(page.getByRole('tab')).toHaveCount(1);
});
test('invalid export width cannot save a previous width',async({page})=>{
 await load(page,signal());await header(page,'Export').click();const panel=page.locator('.export-panel');await panel.getByLabel('Width',{exact:true}).fill('0');await panel.getByLabel('Width',{exact:true}).press('Tab');await expect(panel.getByRole('button',{name:'Save image',exact:true})).toBeDisabled();await expect(panel.locator('.panel-footer')).toContainText('Width');await panel.getByLabel('Width',{exact:true}).fill('1200');await panel.getByLabel('Width',{exact:true}).press('Tab');await expect(panel.getByRole('button',{name:'Save image',exact:true})).toBeEnabled();
});
test('a degenerate peak source cannot reuse another source preview or parameters',async({page})=>{
 let p=addPairs(createProject(),peakFixture.cases[0].points,'Good source');p=addPairs(p,[{x:.4,y:999}],'Degenerate source');await load(page,p);await header(page,'Mathematics').click();await page.getByLabel('Operation',{exact:true}).selectOption('peak-fit');const panel=page.locator('.peak-fit-panel');await panel.getByRole('button',{name:'Fit peaks',exact:true}).click();await expect(panel.getByRole('button',{name:'Add result',exact:true})).toBeVisible();await panel.getByLabel('Source series',{exact:true}).selectOption(p.series[1].id);await expect(panel.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);await expect(panel.getByRole('button',{name:'Fit peaks',exact:true})).toBeDisabled();await expect(panel.locator('.fit-report-scroll')).toHaveCount(0);await expect(page.locator('[data-series]')).toHaveCount(2);await expect(header(page,'Undo')).toBeDisabled();
});
for(const pending of [false,true])test(`revoking XRD source confirmation discards a ${pending?'pending':'completed'} result`,async({page})=>{
 await load(page,xrdFixture().project);await installXrdBridge(page);await header(page,'Mathematics').click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');const panel=page.locator('.xrd-panel');await panel.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});await panel.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');const confirmation=panel.getByLabel('Confirm 2θ / intensity assignment',{exact:true});await confirmation.check();if(pending)await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);await panel.getByRole('button',{name:'Refine profile',exact:true}).click();if(!pending)await expect(panel.getByRole('button',{name:'Add result',exact:true})).toBeVisible();await confirmation.uncheck();if(pending)await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=false);await expect(panel.locator('.analysis-footer')).toHaveAttribute('aria-busy','false');await expect(panel.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);await expect(panel.getByRole('button',{name:'Refine profile',exact:true})).toBeDisabled();await expect(header(page,'Undo')).toBeDisabled();
});
test('native select arrows change their own value and leave object geometry alone',async({page})=>{
 const p=signal(),object=makeObject('arrow',[{mode:'page',pageX:.2,pageY:.2},{mode:'page',pageX:.5,pageY:.5}]);p.objects=[object];await load(page,p);await header(page,'Graph properties').click();await page.getByRole('button',{name:'Graph objects',exact:true}).click();await page.getByRole('button',{name:'Properties: arrow',exact:true}).click();const select=page.locator('.inspector').getByLabel('Arrowhead',{exact:true}),value=await select.inputValue();await select.focus();await select.press('ArrowDown');await select.press('Enter');expect(await select.inputValue()).not.toBe(value);const pending=page.waitForEvent('download');await header(page,'Save').click();const saved=await downloadedGraph(await readFile((await(await pending).path())!));expect(saved.objects[0].anchors).toEqual(object.anchors);
});
test('table confirmation keeps Delete and Escape inside the dialog and defaults to Cancel',async({page})=>{
 const p=signal();p.schemaVersion='1.2.0';p.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}],pasteTable(makeDiagramTable(3,2),0,0,'A\tB\nC\tD',false))];await load(page,p);await page.locator('[data-table-cell="0"] rect').dblclick({position:{x:12,y:12}});await page.keyboard.press('Escape');const editor=page.locator('.diagram-table-editor');await editor.getByRole('button',{name:'Remove row',exact:true}).click();const dialog=page.getByRole('alertdialog');await expect.soft(dialog.getByRole('button',{name:'Cancel',exact:true})).toBeFocused();await dialog.getByRole('button',{name:'Apply',exact:true}).focus();await page.keyboard.press('Delete');await expect(page.locator('[data-object]')).toHaveCount(1);await expect(dialog).toBeVisible();await page.keyboard.press('Escape');await expect(dialog).toHaveCount(0);await expect(page.locator('.table-inspector')).toBeVisible();await expect(header(page,'Undo')).toBeDisabled();
});
test('collapsed analysis cannot focus an invisible actions menu',async({page})=>{
 await load(page,signal());await header(page,'Mathematics').click();const panel=page.locator('.analysis-panel');await panel.getByRole('button',{name:'Collapse panel',exact:true}).click();await expect(panel.getByRole('button',{name:'Panel actions',exact:true})).not.toBeVisible();await panel.getByRole('button',{name:'Expand panel',exact:true}).click();await panel.getByRole('button',{name:'Panel actions',exact:true}).click();await expect(panel.getByRole('searchbox')).toBeVisible();
});

test('switching a pending peak fit to an invalid source cancels the answer',async({page})=>{
 let p=addPairs(createProject(),peakFixture.cases[0].points,'Good source');p=addPairs(p,[{x:.4,y:999}],'Degenerate source');await load(page,p);await header(page,'Mathematics').click();await page.getByLabel('Operation',{exact:true}).selectOption('peak-fit');const panel=page.locator('.peak-fit-panel');let release!:()=>void;const gate=new Promise<void>(resolve=>release=resolve);await page.route('**/analysis.worker.ts*',async route=>{await gate;await route.continue().catch(()=>{})});await panel.getByRole('button',{name:'Fit peaks',exact:true}).click();await panel.getByLabel('Source series',{exact:true}).selectOption(p.series[1].id);release();await page.unroute('**/analysis.worker.ts*');await expect(panel.locator('.analysis-footer')).toHaveAttribute('aria-busy','false');await expect(panel.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);await expect(panel.getByRole('button',{name:'Fit peaks',exact:true})).toBeDisabled();await expect(header(page,'Undo')).toBeDisabled();
});

test('locked table merge controls clearly stay disabled for a selected range',async({page})=>{
 const p=signal();p.schemaVersion='1.2.0';p.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}],makeDiagramTable(2,2))];await load(page,p);await page.locator('[data-table-cell="0"] rect').dblclick({position:{x:12,y:12}});await page.keyboard.press('Escape');const editor=page.locator('.diagram-table-editor');await editor.getByRole('gridcell',{name:'1:1',exact:true}).click();await editor.getByRole('gridcell',{name:'2:2',exact:true}).click({modifiers:['Shift']});await editor.getByText('Placement',{exact:true}).click();await editor.getByLabel('Lock',{exact:true}).check();await editor.getByText('Content',{exact:true}).click();await expect(editor.getByRole('button',{name:'Merge selected cells',exact:true})).toBeDisabled();
});

test('custom table creation and data snapshots reject invalid numeric drafts and retain Cancel',async({page})=>{
 const p=signal();p.schemaVersion='1.2.0';p.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}],makeDiagramTable(2,2))];await load(page,p);await page.locator('.toolbar').hover();await page.locator('[data-tool="table"]').click();const picker=page.getByRole('dialog',{name:'Create table',exact:true});await picker.getByText('Custom size…',{exact:true}).click();await picker.getByLabel('Rows',{exact:true}).fill('0');await picker.getByLabel('Rows',{exact:true}).press('Tab');await expect(picker.getByRole('button',{name:'Create table',exact:true})).toBeDisabled();await picker.getByRole('button',{name:'Close',exact:true}).click();await page.locator('[data-table-cell="0"] rect').dblclick({position:{x:12,y:12}});await page.keyboard.press('Escape');const editor=page.locator('.diagram-table-editor');await editor.getByText('Appearance',{exact:true}).click();await editor.getByRole('button',{name:'Insert values from data',exact:true}).click();const snapshot=page.getByRole('dialog',{name:'Insert values from data',exact:true});await snapshot.getByLabel('Point count',{exact:true}).fill('0');await snapshot.getByLabel('Point count',{exact:true}).press('Tab');await expect(snapshot.getByRole('button',{name:'Apply',exact:true})).toBeDisabled();await snapshot.getByRole('button',{name:'Cancel',exact:true}).click();await expect(snapshot).toHaveCount(0);await expect(page.locator('[data-object]')).toHaveCount(1);
});

test('compact histogram can jump straight from its footer to the rendered preview',async({page})=>{
 await page.setViewportSize({width:520,height:360});
 await load(page,signal());await header(page,'Mathematics').click();
 await page.getByLabel('Operation',{exact:true}).selectOption('histogram');
 const panel=page.locator('.histogram-panel'),body=panel.locator('.panel-body');
 await panel.getByRole('button',{name:'Build histogram',exact:true}).press('Enter');
 await expect(panel.getByRole('button',{name:'Open in a new tab',exact:true})).toBeVisible();
 const before=await body.evaluate(el=>el.scrollTop);
 await panel.getByRole('button',{name:'View preview',exact:true}).press('Enter');
 const preview=panel.getByRole('region',{name:'Preview',exact:true});
 await expect(preview).toBeFocused();
 await expect.poll(()=>body.evaluate(el=>el.scrollTop)).toBeGreaterThan(before);
 await expect(preview.getByRole('img').first()).toBeInViewport();
 await expect(page.getByRole('tab')).toHaveCount(1);
});
