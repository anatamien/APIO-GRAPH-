import {test,expect} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {addPairs,createProject,makeObject} from '../../src/domain/model';
import {downloadedGraph} from './projectDownload';

test('zoomed viewport, data legend and page annotation survive an APH reopen together',async({page,context})=>{
 const viewport={width:1000,height:680};
 await page.setViewportSize(viewport);
 const p=addPairs(createProject(),[{x:10,y:10},{x:30,y:50}],'Measured curve');
 p.viewport={xMin:0,xMax:40,yMin:0,yMax:60};
 p.legend={visible:true,anchor:{mode:'data',x:25,y:48}};
 p.objects=[makeObject('text',[{mode:'page',pageX:.25,pageY:.25}],'Run 16')];
 const load=async(target:typeof page,buffer:Buffer)=>{
  await target.goto('/');
  await target.locator('input[type=file]').first().setInputFiles({name:'Roundtrip.aph',mimeType:'application/json',buffer});
  await expect(target.getByTestId('chart').locator('[data-target="legend"]').getByText('Measured curve')).toBeVisible();
 };
 const positions=async(target:typeof page)=>{
  const chart=target.getByTestId('chart');
  const locators=[chart.locator('[data-target="legend"]'),chart.locator('[data-object="'+p.objects[0].id+'"]')];
  return Promise.all(locators.map(async locator=>{
   await expect(locator).toBeVisible();
   const {x,y}= (await locator.boundingBox())!;
   return {x,y};
  }));
 };
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await load(page,Buffer.from(JSON.stringify(p)));
 const initial=await positions(page);
 await page.getByTestId('chart').hover({position:{x:420,y:250}});
 await page.mouse.wheel(0,-120);
 await expect.poll(async()=>Math.abs((await positions(page))[0].x-initial[0].x)).toBeGreaterThan(1);
 const zoomed=await positions(page);
 expect(zoomed[1]).toEqual(initial[1]);
 const pending=page.waitForEvent('download');
 await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const bytes=await readFile((await(await pending).path())!);
 const saved=await downloadedGraph(bytes);
 expect(saved.viewport).not.toEqual(p.viewport);
 expect(saved.legend).toEqual(p.legend);
 expect(saved.objects).toEqual(p.objects);
 const reopened=await context.newPage();
 await reopened.setViewportSize(viewport);
 await load(reopened,bytes);
 expect(await positions(reopened)).toEqual(zoomed);
});
