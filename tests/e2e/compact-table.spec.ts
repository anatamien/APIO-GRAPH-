import {test,expect,type Page} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,type ProjectDocument} from '../../src/domain/model';
import {makeDiagramTable,pasteTable,tableObject} from '../../src/domain/diagramTable';
import {downloadedGraph} from './projectDownload';

async function load(page:Page,p:ProjectDocument){p.schemaVersion='1.2.0';await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Legacy table.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});await expect(page.locator('[data-diagram-table]')).toBeVisible()}
async function saved(page:Page){const pending=page.waitForEvent('download');await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();return downloadedGraph(await readFile((await(await pending).path())!))}

test('legacy numeric uncertainty stays exact and fits on one line after an undoable content fit',async({page})=>{
 const p=createProject();p.schemaVersion='1.2.0';p.objects=[tableObject([{mode:'page',pageX:.15,pageY:.2}],pasteTable(makeDiagramTable(2,2,true),0,0,'Element\tContent, %\nCo\t34,80 ± 3,05',false))];
 await load(page,p);const value=page.locator('[data-table-cell="3"]'),initialWidth=(await value.locator('rect').boundingBox())!.width;
 await value.locator('rect').dblclick({position:{x:12,y:12}});await page.keyboard.press('Escape');
 await page.locator('.table-inspector').getByRole('button',{name:'Fit contents',exact:true}).first().click();
 await expect(value.locator('tspan')).toHaveCount(1);await expect(value.locator('tspan')).toHaveText('34,80 ± 3,05');expect((await value.locator('rect').boundingBox())!.width).toBeGreaterThan(initialWidth);
 const q=await saved(page);expect(q.objects[0].table!.cells).toEqual(p.objects[0].table!.cells);expect(q.datasets).toEqual(p.datasets);
 await page.keyboard.press('Control+z');expect((await value.locator('rect').boundingBox())!.width).toBe(initialWidth);expect((await saved(page)).objects[0].table).toEqual(p.objects[0].table);
});

test('mixed cell alignment is visible and the center control applies to the whole selected range',async({page})=>{
 const p=createProject(),table=pasteTable(makeDiagramTable(3,2),0,0,'A\t1\nB\t2\nC\t3',false);table.cells[1].align='center';table.cells[3].align='left';table.cells[5].align='right';table.cells[1].fontSizePt=12;table.cells[3].fontSizePt=14;p.objects=[tableObject([{mode:'page',pageX:.15,pageY:.2}],table)];
 await load(page,p);await page.locator('[data-table-cell="1"] rect').dblclick({position:{x:12,y:12}});await page.keyboard.press('Escape');await page.locator('[data-table-cell="5"] rect').click({position:{x:12,y:12},modifiers:['Shift']});
 const inspector=page.locator('.table-inspector'),size=inspector.getByLabel('Cell font size, pt',{exact:true});await expect(size).toHaveAttribute('placeholder','Mixed');await size.fill('12');await size.press('Tab');const sized=await saved(page);expect([1,3,5].every(i=>sized.objects[0].table!.cells[i].fontSizePt===12)).toBe(true);
 const alignment=inspector.getByRole('radiogroup',{name:'Cell alignment',exact:true});await expect(alignment.getByRole('radio',{checked:true})).toHaveCount(0);
 await alignment.getByRole('radio',{name:'Center',exact:true}).click();const q=await saved(page);expect([1,3,5].every(i=>q.objects[0].table!.cells[i].align==='center')).toBe(true);expect(q.objects[0].table!.cells.map(c=>c.text)).toEqual(table.cells.map(c=>c.text));
 await page.keyboard.press('Control+z');expect((await saved(page)).objects[0].table!.cells.map(c=>c.align)).toEqual(table.cells.map(c=>c.align));
});

test('choosing the first cell color again applies it to every selected cell with mixed colors',async({page})=>{
 const p=createProject(),table=pasteTable(makeDiagramTable(3,2),0,0,'A\t1\nB\t2\nC\t3',false);for(const i of [1,3,5])table.cells[i].color=i===3?'#476E98':'#C62828';p.objects=[tableObject([{mode:'page',pageX:.15,pageY:.2}],table)];await load(page,p);
 await page.locator('[data-table-cell="1"] rect').dblclick({position:{x:12,y:12}});await page.keyboard.press('Escape');await page.locator('[data-table-cell="5"] rect').click({position:{x:12,y:12},modifiers:['Shift']});await page.locator('.table-inspector').getByRole('button',{name:'Color #C62828',exact:true}).click();
 const q=await saved(page);expect([1,3,5].every(i=>q.objects[0].table!.cells[i].color==='#C62828')).toBe(true);expect(q.objects[0].table!.cells.map(c=>c.text)).toEqual(table.cells.map(c=>c.text));
});
