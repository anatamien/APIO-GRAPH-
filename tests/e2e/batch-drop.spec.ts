import {readWorkspace} from '../../src/features/workspace/archive';
import {test,expect,type Page} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {downloadedGraph} from './projectDownload';
import {addPairs,createProject,type ProjectDocument} from '../../src/domain/model';

async function drop(page:Page,includeInvalid=false){
 await page.evaluate(bad=>{
  const data=new DataTransfer();
  for(let i=0;i<20;i++)data.items.add(new File([bad&&i===5?'not XY':('X;Y\n1;'+(i+20)+'\n2;'+(i+40))], 'Curve-'+String(i+1).padStart(2,'0')+'.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 },includeInvalid);
}
test.beforeEach(async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
});
test('overlay preserves all twenty dropped XY files',async({page})=>{
 await drop(page);
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','40');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(saved.datasets.map(d=>d.name)).toEqual(Array.from({length:20},(_,i)=>'Curve-'+String(i+1).padStart(2,'0')));
 expect(saved.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual(Array.from({length:20},(_,i)=>[[1,i+20],[2,i+40]]));
});
test('twenty files open as twenty separately named graphs',async({page})=>{
 await drop(page);
 await page.getByRole('button',{name:'Separate tabs',exact:true}).click();
 await expect(page.getByRole('tab')).toHaveCount(20);
 await page.getByRole('tab',{name:'Curve-01',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
 await expect(page.getByRole('tab',{name:'Curve-20',exact:true})).toHaveCount(1);
});
test('separate tabs report an invalid dropped file without losing the others',async({page})=>{
 await drop(page,true);
 await page.getByRole('button',{name:'Separate tabs',exact:true}).click();
 await expect(page.getByRole('tab')).toHaveCount(19);
 await expect(page.getByRole('tab',{name:'Curve-06',exact:true})).toHaveCount(0);
 await expect(page.getByText(/Curve-06\.txt/)).toBeVisible();
});
test('cancel leaves the original workspace unchanged',async({page})=>{
 const before=await page.getByRole('tab').count();
 await drop(page);
 await page.getByRole('button',{name:'Cancel',exact:true}).click();
 await expect(page.getByRole('tab')).toHaveCount(before);
 await expect(page.locator('.import-panel')).toHaveCount(0);
});test('long batch failure report opens at the top and scrolls by keyboard',async({page})=>{
 await page.setViewportSize({width:520,height:360});
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['X;Y\n1;2\n2;4'],'valid.txt'));
  for(let i=1;i<=19;i++)data.items.add(new File(['not XY'],'bad-'+i+'.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 const dialog=page.getByRole('dialog',{name:/bad-1\.txt/});
 const message=dialog.locator('p');
 await expect(message).toBeFocused();
 await expect.poll(()=>message.evaluate(el=>el.scrollTop)).toBe(0);
 await page.keyboard.press('End');
 await expect.poll(()=>message.evaluate(el=>el.scrollTop)).toBeGreaterThan(0);
 await page.keyboard.press('Tab');
 await expect(dialog.getByRole('button',{name:'Close',exact:true})).toBeFocused();
 await page.keyboard.press('Escape');
 await expect(dialog).toHaveCount(0);
});
test('batch accepts the standard 2theta column header',async({page})=>{
 await page.evaluate(()=>{
  const data=new DataTransfer();
  for(const name of ['scan-a.txt','scan-b.txt'])data.items.add(new File(['2theta;Intensity\n21.35;200\n30.38;340'],name));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4',{timeout:3000});
});

test('overlay labels only axes shared by all imported files',async({page})=>{
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['Time;Signal\n1;2\n3;4'],'time.txt'));
  data.items.add(new File(['Temperature;Signal\n5;6\n7;8'],'temperature.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(saved.axes.x.label).toBe('X');
 expect(saved.axes.y.label).toBe('Signal');
 expect(saved.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[1,2],[3,4]],[[5,6],[7,8]]]);
});

test('overlay distinguishes two dropped files with the same filename',async({page},info)=>{
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['X;Y\n1;2\n3;4'],'scan.txt'));
  data.items.add(new File(['X;Y\n5;6\n7;8'],'scan.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4');
 await page.screenshot({path:info.outputPath('duplicate-curves.png')});
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(saved.datasets.map(d=>d.name)).toEqual(['scan','scan (2)']);
 expect(saved.datasets.map(d=>d.source.displayName)).toEqual(['scan.txt','scan.txt']);
 expect(saved.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[1,2],[3,4]],[[5,6],[7,8]]]);
});

test('a second drop while choosing destination tells the user to retry without replacing the first batch',async({page})=>{
 await page.setViewportSize({width:520,height:360});
 const send=(prefix:string)=>page.evaluate(p=>{
  const d=new DataTransfer();
  for(let i=0;i<2;i++)d.items.add(new File(['X;Y\n1;2\n3;4'],p+'-'+i+'.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 },prefix);
 await send('first');
 const dialog=page.getByRole('dialog');
 await expect(dialog.getByRole('button',{name:'One graph',exact:true})).toBeFocused();
 await send('second');
 await expect(dialog.getByRole('status')).toHaveText('The new files were not added. Drop them again after closing this dialog.');
 await expect(dialog.getByRole('button',{name:'One graph',exact:true})).toBeFocused();
 await dialog.getByRole('button',{name:'Separate tabs',exact:true}).click();
 await expect(page.getByRole('tab',{name:'first-0',exact:true})).toBeVisible();
 await expect(page.getByRole('tab',{name:'second-0',exact:true})).toHaveCount(0);
 await send('second');
 await expect(dialog).toBeVisible();
 await page.keyboard.press('Escape');
 await expect(dialog).toHaveCount(0);
 await expect(page.getByRole('tab')).toHaveCount(2);
});

test('one file with an oversized column title does not block valid separate tabs',async({page})=>{
 await expect(page.locator('.app')).toBeVisible();
 await page.evaluate(()=>{
  const d=new DataTransfer();
  d.items.add(new File(['X;Signal\n1;2\n3;4'],'good.txt'));
  d.items.add(new File(['X;'+'.'.repeat(170)+'TooLong'.repeat(100)+'\n5;6\n7;8'],'long-header.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'Separate tabs',exact:true}).click();
 await expect(page.getByRole('tab',{name:'good',exact:true})).toBeVisible();
 await expect(page.getByRole('tab',{name:'long-header',exact:true})).toBeVisible();
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(saved.axes.y.label).toBe('Y');
 expect(saved.datasets[0].points.map(({x,y})=>[x,y])).toEqual([[5,6],[7,8]]);
});

test('overlay keeps axis labels with canonically equivalent Unicode units',async({page})=>{
 await expect(page.locator('.app')).toBeVisible();
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['Distance (\u00c5);Voltage (mV)\n1;2\n3;4'],'one.txt'));
  data.items.add(new File(['Distance (\u212b);Voltage (MV)\n5;6\n7;8'],'two.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const graph=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(graph.axes.x.label).toBe('Distance (\u00c5)');
 expect(graph.axes.y.label).toBe('Y');
});

test('XY measurement files join a batch with TXT files',async({page})=>{
 await expect(page.locator('.app')).toBeVisible();
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['1 2\n3 4'],'standard.XY'));
  data.items.add(new File(['5 6\n7 8'],'run.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click({timeout:3500});
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const graph=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(graph.datasets.map(d=>d.source.displayName)).toEqual(['standard.XY','run.txt']);
 expect(graph.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[1,2],[3,4]],[[5,6],[7,8]]]);
});

test('partial overlay reports the original line and column to fix in a skipped file',async({page})=>{
 await expect(page.locator('.app')).toBeVisible();
 await page.evaluate(()=>{
  const d=new DataTransfer();
  d.items.add(new File(['X;Y\n1;2\n3;4'],'good.txt'));
  d.items.add(new File(['# instrument report\nX;Y\n5;6\n7;broken\n9;10'],'repair.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 const report=page.getByRole('dialog');
 await expect(report).toContainText('Imported files: 1');
 await expect(report).toContainText('repair.txt: Could not read all X/Y rows (line 4, column 2)');
 await page.keyboard.press('Escape');
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const g=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(g.datasets.map(d=>d.source.displayName)).toEqual(['good.txt']);
 expect(Object.values((g.extensions.sourceRows as Record<string,Record<string,number>>)[g.datasets[0].id]).sort()).toEqual([2,3]);
});

test('mixed drop with an image identifies it without calling it a project',async({page})=>{
 await page.setViewportSize({width:520,height:360});
 await expect(page.locator('.app')).toBeVisible();
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['X;Y\n1;2\n3;4'],'series.txt'));
  data.items.add(new File([new Uint8Array([137,80,78,71])],'preview.png',{type:'image/png'}));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await expect(page.getByRole('status')).toHaveText('No files were imported. Try again without unsupported files such as preview.png.');
 await expect(page.getByRole('dialog')).toHaveCount(0);
 await expect(page.getByRole('tab',{name:'series',exact:true})).toHaveCount(0);
});

test('batch reports a comment-only measurement as having no data rows',async({page})=>{
 await expect(page.locator('.app')).toBeVisible();
 await page.evaluate(()=>{
  const files=new DataTransfer();
  files.items.add(new File(['# Instrument notes only\n\n'],'empty.txt'));
  files.items.add(new File(['X;Y\n1;2\n3;4'],'readable.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:files,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 const report=page.getByRole('dialog');
 await expect(report).toContainText('Imported files: 1');
 await expect(report).toContainText('empty.txt: No data rows found');
 await page.keyboard.press('Escape');
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
});

test('batch encoding failure tells how to reopen a file and choose its encoding',async({page})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 const send=async(batch:boolean)=>page.evaluate(two=>{
  const files=new DataTransfer();
  files.items.add(new File([new Uint8Array([0xd2,59,89,10,49,59,50,10,51,59,52])],'legacy.txt'));
  if(two)files.items.add(new File(['X;Y\n5;6\n7;8'],'valid.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:files,bubbles:true,cancelable:true}));
 },batch);
 await send(true);
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 const report=page.getByRole('dialog');
 await expect(report).toContainText('Imported files: 1');
 await expect(report).toContainText('legacy.txt: Text encoding could not be detected. Open this file separately to choose its encoding.');
 await page.keyboard.press('Escape');
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
 await send(false);
 await expect(page.getByRole('combobox').filter({has:page.locator('option[value=windows-1251]')})).toHaveValue('windows-1251');
});

test('batch overlay is a separate project and leaves the existing source graph unchanged',async({page})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 const seed=addPairs(createProject(),[{x:2,y:5},{x:7,y:11}],'Existing measurement');
 seed.axes.x.label='Temperature';
 seed.axes.y.label='Intensity';
 await page.locator('input[type=file]').first().setInputFiles({name:'source.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(seed))});
 await expect(page.getByRole('tab',{name:'source.aph',exact:true})).toBeVisible();
 const save=async()=>{
  const pending=page.waitForEvent('download');
  await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
  return await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 };
 await page.evaluate(()=>{
  const d=new DataTransfer();
  d.items.add(new File(['Time;Voltage\n21;8\n22;9'],'first.txt'));
  d.items.add(new File(['Time;Voltage\n41;18\n42;19'],'second.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByRole('tab')).toHaveCount(2);
 const overlay=await save();
 expect(overlay.project.id).not.toBe(seed.project.id);
 expect(overlay.axes.x.label).toBe('Time');
 expect(overlay.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[21,8],[22,9]],[[41,18],[42,19]]]);
 await page.getByRole('tab',{name:'source.aph',exact:true}).click();
 const original=await save();
 expect(original.project.id).toBe(seed.project.id);
 expect(original.axes).toEqual(seed.axes);
 expect(original.datasets).toEqual(seed.datasets);
});

test('keyboard batch success focuses the active destination tab',async({page})=>{
 await page.setViewportSize({width:520,height:360});
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 const seed=addPairs(createProject(),[{x:2,y:5},{x:7,y:11}],'Previous measurement');
 await page.locator('input[type=file]').first().setInputFiles({name:'source.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(seed))});
 const opener=page.getByRole('tab',{name:'source.aph',exact:true});
 await opener.focus();
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['1 2\n3 4'],'first.txt'));
  data.items.add(new File(['5 6\n7 8'],'second.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await expect(page.getByRole('dialog').getByRole('button',{name:'One graph',exact:true})).toBeFocused();
 await page.keyboard.press('Tab');
 await expect(page.getByRole('dialog').getByRole('button',{name:'Separate tabs',exact:true})).toBeFocused();
 await page.keyboard.press('Enter');
 const newActive=page.getByRole('tab',{name:'second',exact:true});
 await expect(newActive).toHaveAttribute('aria-selected','true');
 await expect(newActive).toBeFocused();
});

test('batch overlay parses each decimal format without reordering duplicate X values',async({page})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 await page.evaluate(()=>{
  const d=new DataTransfer();
  d.items.add(new File(['# calibration trace\nX;Y\n2,25;4,5e-3\n0,125;\u22121,25\n2,25;8,75\n'],'comma.csv'));
  d.items.add(new File(['X\tY\n-1.5\t.25\n3.75\t2e-8\n'],'point.tsv'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','5');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const doc=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(doc.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[2.25,.0045],[.125,-1.25],[2.25,8.75]],[[-1.5,.25],[3.75,2e-8]]]);
 const sourceRows=doc.extensions.sourceRows as Record<string,Record<string,number>>;
 expect(doc.datasets.map(d=>d.points.map(p=>sourceRows[d.id][p.id]))).toEqual([[3,4,5],[2,3]]);
});

test('a partially imported batch reopens from APH with both graphs and source rows',async({page,browser})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 await page.evaluate(()=>{
  const d=new DataTransfer();
  d.items.add(new File(['# instrument A\nX;Y\n1;2\n3;4'],'alpha.txt'));
  d.items.add(new File(['X;Y\n5;bad\n7;8'],'broken.txt'));
  d.items.add(new File(['X;Y\n5;6\n7;8'],'beta.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'Separate tabs',exact:true}).click();
 await expect(page.getByRole('dialog')).toContainText('Imported files: 2');
 await page.keyboard.press('Escape');
 await expect(page.getByRole('tab',{name:'beta',exact:true})).toHaveAttribute('aria-selected','true');
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const bytes=await readFile((await (await pending).path())!);
 const fresh=await browser.newPage({baseURL:new URL(page.url()).origin});
 try{
  await fresh.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
  await fresh.goto('/');
  await fresh.locator('input[type=file]').first().setInputFiles({name:'partial-batch.aph',mimeType:'application/octet-stream',buffer:bytes});
  await expect(fresh.getByRole('tab')).toHaveCount(2);
  await expect(fresh.getByRole('tab',{name:'beta',exact:true})).toHaveAttribute('aria-selected','true');
  for(const [name,rows,pairs] of [['alpha',[3,4],[[1,2],[3,4]]],['beta',[2,3],[[5,6],[7,8]]]] as const){
   await fresh.getByRole('tab',{name,exact:true}).click();
   await expect(fresh.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
   const pending=fresh.waitForEvent('download');await fresh.locator('header').getByRole('button',{name:'Save',exact:true}).click();
   const saved=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
   const dataset=saved.datasets[0];
   expect(dataset.source.displayName).toBe(name+'.txt');
   expect(dataset.points.map(({x,y})=>[x,y])).toEqual(pairs);
   const mappings=saved.extensions.sourceRows as Record<string,Record<string,number>>;
   expect(dataset.points.map(point=>mappings[dataset.id][point.id])).toEqual(rows);
  }
 }finally{await fresh.close()}
});

test('undo and redo of a manual append stay isolated from a partial batch overlay',async({page})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 const seed=addPairs(createProject(),[{x:1,y:2},{x:3,y:4}],'Seed data');
 const file=page.locator('input[type=file]').first();
 await file.setInputFiles({name:'source.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(seed))});
 await expect(page.getByRole('tab',{name:'source.aph',exact:true})).toBeVisible();
 await file.setInputFiles({name:'append.txt',mimeType:'text/plain',buffer:Buffer.from('X;Y\n1;11\n2;12\n3;13')});
 const panel=page.locator('.import-panel');
 await panel.getByRole('radio',{name:'Add to current graph',exact:true}).check();
 await panel.getByRole('button',{name:'Plot',exact:true}).click();
 const chart=page.getByTestId('chart');
 await expect(chart).toHaveAttribute('data-raw-point-count','5');
 await page.evaluate(()=>{
  const batch=new DataTransfer();
  batch.items.add(new File(['X;Y\n21;22\n23;24'],'short.txt'));
  batch.items.add(new File(['X;Y\n31;32\n33;34\n35;36'],'long.txt'));
  batch.items.add(new File(['X;Y\n41;42\n43;broken'],'broken.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:batch,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 const report=page.getByRole('dialog');
 await expect(report).toContainText('Imported files: 2');
 await expect(report).toContainText('broken.txt: Could not read all X/Y rows (line 3, column 2)');
 await page.keyboard.press('Escape');
 const overlay=page.getByRole('tab',{name:'Imported curves',exact:true});
 await expect(overlay).toHaveAttribute('aria-selected','true');
 await expect(chart).toHaveAttribute('data-raw-point-count','5');
 await page.getByRole('tab',{name:'source.aph',exact:true}).click();
 await page.locator('header').getByRole('button',{name:'Undo',exact:true}).click();
 await expect(chart).toHaveAttribute('data-raw-point-count','2');
 await page.locator('header').getByRole('button',{name:'Redo',exact:true}).click();
 await expect(chart).toHaveAttribute('data-raw-point-count','5');
 await overlay.click();
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const graph=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(graph.datasets.map(d=>d.source.displayName)).toEqual(['short.txt','long.txt']);
 expect(graph.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[21,22],[23,24]],[[31,32],[33,34],[35,36]]]);
});

test('a skipped batch file can be reopened alone with manual column mapping',async({page})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 const send=(batch:boolean)=>page.evaluate(two=>{
  const d=new DataTransfer();
  if(two)d.items.add(new File(['X;Y\n1;2\n3;4'],'valid.txt'));
  d.items.add(new File(['Sample;Reading;Time\nA;101;0.5\nB;205;1.5'],'manual-map.csv'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 },batch);
 await send(true);
 await page.getByRole('button',{name:'One graph',exact:true}).click();
 const report=page.getByRole('dialog');
 await expect(report).toContainText('Imported files: 1');
 await expect(report).toContainText('manual-map.csv: Could not read all X/Y rows (line 2, column 1)');
 await page.keyboard.press('Escape');
 const chart=page.getByTestId('chart');
 await expect(chart).toHaveAttribute('data-raw-point-count','2');
 const panel=page.locator('.import-panel');
 const selectMapping=async()=>{
  await send(false);
  await panel.getByRole('radio',{name:'Add to current graph',exact:true}).check();
  await panel.getByLabel('X column 1',{exact:true}).selectOption('2');
  await panel.getByLabel('Y column 1',{exact:true}).selectOption('1');
  await expect(panel.getByRole('button',{name:'Plot',exact:true})).toBeEnabled();
 };
 await selectMapping();
 await panel.getByRole('button',{name:'Cancel',exact:true}).click();
 await expect(chart).toHaveAttribute('data-raw-point-count','2');
 await selectMapping();
 await panel.getByRole('button',{name:'Plot',exact:true}).click();
 await expect(chart).toHaveAttribute('data-raw-point-count','4');
 await expect(page.getByRole('tab')).toHaveCount(1);
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const graph=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
 expect(graph.datasets.map(d=>d.points.map(({x,y})=>[x,y]))).toEqual([[[1,2],[3,4]],[[.5,101],[1.5,205]]]);
 expect(graph.datasets.map(d=>d.source.displayName)).toEqual(['valid.txt','manual-map.csv']);
});

test('narrow separate-tabs batch keeps same-named XY files and quoted TXT independent',async({page})=>{
 await page.setViewportSize({width:520,height:360});
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 await page.evaluate(()=>{
  const d=new DataTransfer();
  d.items.add(new File(['5.0000\t12\r\n5.0200\t13\r\n'],'scan.xy'));
  d.items.add(new File(['7.5000 21\n7.5200 22\n7.5400 23\n'],'scan.xy'));
  d.items.add(new File(['X;Y\n10;11\n12;bad'],'broken.txt'));
  d.items.add(new File(['"2theta";"Counts total"\r\n21.5;104\r\n21.52;111\r\n'],'reference.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:d,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'Separate tabs',exact:true}).click();
 const report=page.getByRole('dialog');
 await expect(report).toContainText('Imported files: 3');
 await expect(report).toContainText('broken.txt: Could not read all X/Y rows');
 await page.keyboard.press('Escape');
 await expect(page.getByRole('tab')).toHaveCount(3);
 await expect(page.getByRole('tab',{name:'reference',exact:true})).toHaveAttribute('aria-selected','true');
 for(const [label,filename,pairs] of [
  ['scan (1)','scan.xy',[[5,12],[5.02,13]]],
  ['scan (2)','scan.xy',[[7.5,21],[7.52,22],[7.54,23]]],
  ['reference','reference.txt',[[21.5,104],[21.52,111]]],
 ] as const){
  const tab=page.getByRole('tab',{name:label,exact:true});
  await tab.click();
  await expect(tab).toHaveAttribute('aria-selected','true');
  const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
  const graph=await downloadedGraph(await readFile((await (await pending).path())!)) as ProjectDocument;
  expect(graph.datasets).toHaveLength(1);
  expect(graph.datasets[0].source.displayName).toBe(filename);
  expect(graph.datasets[0].points.map(({x,y})=>[x,y])).toEqual(pairs);
  if(label==='reference')expect([graph.axes.x.label,graph.axes.y.label]).toEqual(['2theta','Counts total']);
 }
});

for(const destination of ['One graph','Separate tabs'] as const)test('twenty mixed measurement files preserve existing APH and source rows: '+destination,async({page})=>{
 await expect(page.locator('.app')).toBeVisible({timeout:15000});
 const seed=addPairs(createProject(),[{x:-1,y:8},{x:9,y:3}],'Existing sample');
 seed.axes.y.label='Original signal';
 await page.locator('input[type=file]').first().setInputFiles({name:'kept.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(seed))});
 await expect(page.getByRole('tab',{name:'kept.aph',exact:true})).toBeVisible();
 const samples=Array.from({length:20},(_,i)=>({
  name:'measurement-'+i+'.'+(['txt','csv','tsv','xy'][i%4]),
  delimiter:[';',',','\t',' '][i%4],
  comma:i%4===2,
  points:Array.from({length:2+i%3},(_,j)=>[i+.125*j,-(i*10+j+.25)]),
 }));
 await page.evaluate(list=>{
  const data=new DataTransfer();
  for(const item of list){
   const number=(n:number)=>item.comma?String(n).replace('.',','):String(n);
   const body=['# synthetic run',['X','Y'].join(item.delimiter),...item.points.map(pair=>pair.map(number).join(item.delimiter))].join(item.comma?'\n':'\r\n');
   data.items.add(new File([body],item.name));
  }
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 },samples);
 await page.getByRole('button',{name:destination,exact:true}).click();
 await expect(page.getByRole('status')).toHaveText('Imported files: 20');
 await expect(page.getByRole('tab')).toHaveCount(destination==='One graph'?2:21);
 const pending=page.waitForEvent('download');await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=await readWorkspace(new Uint8Array(await readFile((await (await pending).path())!)));
 const graphs=saved.manifest.tabs.map(tab=>saved.graph(tab.id));
 const original=graphs.find(graph=>graph.project.id===seed.project.id)!;
 expect(original.axes).toEqual(seed.axes);
 expect(original.datasets).toEqual(seed.datasets);
 const current=graphs.filter(graph=>graph.project.id!==seed.project.id);
 expect(current).toHaveLength(destination==='One graph'?1:20);
 expect(current.flatMap(graph=>graph.datasets.map(d=>d.source.displayName))).toEqual(samples.map(s=>s.name));
 for(const sample of samples){
  const graph=current.find(graph=>graph.datasets.some(d=>d.source.displayName===sample.name))!;
  const dataset=graph.datasets.find(d=>d.source.displayName===sample.name)!;
  expect(dataset.points.map(p=>[p.x,p.y])).toEqual(sample.points);
  const sourceRows=graph.extensions.sourceRows as Record<string,Record<string,number>>;
  expect(dataset.points.map(p=>sourceRows[dataset.id][p.id])).toEqual(sample.points.map((_,i)=>i+3));
 }
});
