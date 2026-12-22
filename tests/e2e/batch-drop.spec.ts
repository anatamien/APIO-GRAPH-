import {test,expect,type Page} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {downloadedGraph} from './projectDownload';
import type {ProjectDocument} from '../../src/domain/model';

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
});