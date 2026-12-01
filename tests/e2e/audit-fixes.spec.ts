import {test,expect} from '@playwright/test';
import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {largeProject} from '../fixtures/large-data';
import {createProject,addPairs,makeObject} from '../../src/domain/model';
import {makeDiagramTable,tableObject} from '../../src/domain/diagramTable';
import {ownXYOrigin} from '../fixtures/origin';
import {writeOriginArchive} from '../../src/features/origin/archive';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {id} from '../../src/domain/model';
import {initialOriginView} from '../../src/features/origin/history';

test.beforeEach(async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
});

test('a million-row table reaches the last point, edits it, undoes it and retains every original value on save',async({page},info)=>{
 test.setTimeout(120000);
 const p=largeProject(1_000_000),last=p.datasets[0].points.at(-1)!;
 const fixture=info.outputPath('Million.aph');await writeFile(fixture,JSON.stringify(p));await page.locator('input[type=file]').setInputFiles(fixture);
 await page.locator('.app-header').getByRole('button',{name:'Data table',exact:true}).click();
 const grid=page.locator('.data-grid');await grid.focus();await grid.press('Control+End');
 await expect(grid.locator('tr[data-point-id]').last()).toHaveAttribute('aria-rowindex','1000001');
 expect(await grid.locator('tr[data-point-id]').count()).toBeLessThan(40);
 const y=grid.getByRole('button',{name:`Y 1000000: ${last.y}`,exact:true});await y.dblclick();
 await grid.getByLabel('Y 1000000',{exact:true}).fill('1.2345678901234567');await grid.getByLabel('Y 1000000',{exact:true}).press('Enter');
 await expect(grid.getByRole('button',{name:'Y 1000000: 1.2345678901234567',exact:true})).toBeVisible();
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();await expect(y).toBeVisible();
 await grid.focus();await grid.press('Control+Home');await expect(grid.locator('tr[data-point-id]').first()).toHaveAttribute('aria-rowindex','2');
 // Also exercise a real scrollbar jump rather than only the keyboard shortcut.
 await grid.evaluate(el=>{el.scrollTop=el.scrollHeight});await expect(grid.locator('tr[data-point-id]').last()).toHaveAttribute('aria-rowindex','1000001');
 const pending=page.waitForEvent('download');await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=JSON.parse(await readFile((await(await pending).path())!,'utf-8'));
 const hash=(points:unknown)=>createHash('sha256').update(JSON.stringify(points)).digest('hex');
 expect(saved.datasets[0].points).toHaveLength(1_000_000);expect(hash(saved.datasets[0].points)).toBe(hash(p.datasets[0].points));
});

test('local symbol button targets its own field without first focusing it',async({page})=>{
 const p=addPairs(createProject(),[{x:0,y:0},{x:1,y:1}],'Source');p.objects=[makeObject('text',[{mode:'page',pageX:.3,pageY:.3}],'Signal')];
 await page.locator('input[type=file]').setInputFiles({name:'Symbols.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('[data-object] text').dblclick();await page.locator('.inspector .panel-header h2').click();
 const field=page.getByLabel('Content',{exact:true});const before=await field.inputValue();
 await page.getByRole('button',{name:'Symbols',exact:true}).click();const palette=page.getByRole('dialog',{name:'Symbols',exact:true});
 await expect(palette.getByRole('button',{name:'Copy symbol',exact:true})).toHaveCount(0);
 await palette.getByLabel('Find symbol').fill('delta');await palette.getByRole('button',{name:'Δ · delta uppercase',exact:true}).click();
 expect((await field.inputValue()).replace('Δ','')).toBe(before);await expect(field).toBeFocused();
});

test('table grids expose rows and columns while keeping cell interaction and compact picker layout',async({page})=>{
 const p=addPairs(createProject(),[{x:0,y:0},{x:1,y:1}],'Source');p.schemaVersion='1.2.0';p.objects=[tableObject([{mode:'page',pageX:.2,pageY:.3}],makeDiagramTable(3,2))];
 await page.locator('input[type=file]').setInputFiles({name:'Grid.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('[data-table-cell="0"]').dblclick({position:{x:45,y:20}});await page.locator('.table-cell-editor textarea').press('Escape');
 const grid=page.locator('.diagram-cell-grid');await expect(grid.getByRole('row')).toHaveCount(3);await expect(grid.getByRole('row').nth(1).getByRole('gridcell')).toHaveCount(2);
 await grid.getByRole('gridcell',{name:'2:2',exact:true}).click();await expect(grid.getByRole('gridcell',{name:'2:2',exact:true})).toHaveAttribute('aria-selected','true');
 await page.locator('.toolbar').hover();await page.locator('[data-tool="table"]').click();
 const picker=page.locator('.table-size-grid');await expect(picker.getByRole('row')).toHaveCount(8);await expect(picker.getByRole('row').nth(7).getByRole('gridcell')).toHaveCount(8);
 await picker.getByRole('gridcell',{name:'3 × 3',exact:true}).press('ArrowRight');await expect(picker.getByRole('gridcell',{name:'3 × 4',exact:true})).toBeFocused();
});

test('Origin separator announces keyboard, reset and pointer resizing values',async({page})=>{
 const {model,resources}=await ownXYOrigin();await page.locator('input[type=file]').setInputFiles({name:'Origin.aph',mimeType:'application/zip',buffer:Buffer.from(await writeOriginArchive(model,resources,initialOriginView(model)))});
 const divider=page.getByRole('separator');await divider.focus();const before=Number(await divider.getAttribute('aria-valuenow'));
 await divider.press('ArrowRight');await expect(divider).toHaveAttribute('aria-valuenow',String(before+10));
 await divider.dblclick();await expect(divider).toHaveAttribute('aria-valuenow','260');
 const b=(await divider.boundingBox())!;await page.mouse.move(b.x+2,b.y+30);await page.mouse.down();await page.mouse.move(b.x+42,b.y+30);await page.mouse.up();
 expect(Number(await divider.getAttribute('aria-valuenow'))).toBeGreaterThan(280);
});

test('compressed OPJU is identified honestly and its original bytes survive APH roundtrip',async({page})=>{
 const bytes=Buffer.concat([Buffer.from('CPYUA 4.3668 178\n'),Buffer.from([0x80,0x33,1,2,3,10])]);
 await page.locator('input[type=file]').setInputFiles({name:'Own compressed.opju',mimeType:'application/octet-stream',buffer:bytes});
 await expect(page.locator('.origin-workspace')).toBeVisible();await expect(page.getByRole('alertdialog')).toHaveCount(0);
 const pending=page.waitForEvent('download');await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
 const workspace=await readWorkspace(new Uint8Array(await readFile((await(await pending).path())!))),saved=workspace.origin(workspace.manifest.activeId!);
 expect(saved.model.source.detected).toMatchObject({family:'opju',build:3668,version:null,canDecode:false,reason:'COMPRESSED_OPJU_UNSUPPORTED'});
 expect(saved.model.columns).toHaveLength(0);expect(saved.resources.get('original')).toEqual(new Uint8Array(bytes));
});

test('workspace loading is named APIO and tabs keep a main landmark, independent close actions and a rename target',async({page})=>{
 const a=id(),b=id(),p=addPairs(createProject(),[{x:0,y:0},{x:1,y:1}],'Source');
 await page.evaluate(()=>{const state=Object.assign(window,{loadLabels:[] as string[]});new MutationObserver(()=>{const label=document.querySelector('.origin-loading')?.getAttribute('aria-label');if(label)state.loadLabels.push(label)}).observe(document.body,{subtree:true,childList:true})});
 const bytes=await writeWorkspace({id:id(),activeId:a,tabs:[{id:a,label:'First',project:p},{id:b,label:'Second',project:p}]});
 await page.locator('input[type=file]').setInputFiles({name:'Workspace.aph',mimeType:'application/zip',buffer:Buffer.from(bytes)});
 await expect(page.getByRole('tab')).toHaveCount(2);expect(await page.evaluate(()=>Reflect.get(window,'loadLabels') as string[])).toContain('Reading APIO project…');
 await expect(page.getByRole('main')).toHaveCount(1);await expect(page.getByRole('tabpanel')).toHaveAttribute('id','graph-editor-panel');
 await page.getByRole('tab',{name:'First',exact:true}).focus();await page.keyboard.press('ArrowRight');await expect(page.getByRole('tab',{name:'Second',exact:true})).toHaveAttribute('aria-selected','true');
 await page.getByRole('button',{name:'Close graph: First',exact:true}).click();await expect(page.getByRole('tab')).toHaveCount(1);
 await page.getByRole('tab').dblclick();const rename=page.getByLabel('Rename tab',{exact:true});await expect(rename).toHaveAttribute('id',`graph-tab-${b}`);await rename.fill('ΔH');await rename.press('Enter');await expect(page.getByRole('tab',{name:'ΔH',exact:true})).toBeVisible();
 const icon=await page.locator('link[rel=icon]').getAttribute('href');expect((await page.request.get(icon!)).status()).toBe(200);
});
