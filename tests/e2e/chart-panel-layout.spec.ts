import {readFile} from 'node:fs/promises';
import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';

for(const [width,height] of [[900,650],[520,360]])test(`focused chart and export panels ${width}x${height}`,async({page},info)=>{
 await page.setViewportSize({width,height});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 const project=addPairs(createProject(),[{x:0,y:1},{x:1,y:3},{x:2,y:5}],'Sample');
 await page.locator('input[type=file]').setInputFiles({name:'sample.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 const header=(name:string)=>page.locator('header').getByRole('button',{name,exact:true});
 const chart=page.getByTestId('chart');
 await expect(chart).toBeVisible();
 for(const [name,selector] of [['Graph properties','.graph-properties'],['Export','.export-panel']]){
  await header(name).click();
  const panel=page.locator(selector);
  await expect(panel).toBeVisible();
  const props=await panel.boundingBox();
  expect(props).not.toBeNull();
  if(width===520){
   await expect(chart).toBeHidden();
   expect(props!.width).toBeCloseTo(width);
  }else{
   await expect(chart).toBeVisible();
   await expect.poll(async()=>{const c=await chart.boundingBox();return c!.x+c!.width-props!.x}).toBeLessThanOrEqual(1);
  }
  if(name==='Graph properties'){
   const stroke=panel.getByLabel('Line style',{exact:true});
   await stroke.selectOption('dot');
   await expect(panel.locator('.series-stroke-sample line')).toHaveAttribute('stroke-dasharray','2 4');
   if(width===900){
    const curve=chart.locator('[data-series] path').first();
    const before=await curve.getAttribute('d');
    const box=(await chart.boundingBox())!;
    await page.mouse.move(box.x+box.width*.55,box.y+box.height*.52);
    await page.mouse.wheel(0,-160);
    await expect(curve).not.toHaveAttribute('d',before!);
    await expect(panel).toBeVisible();
    const downloaded=page.waitForEvent('download');
    await header('Save').click();
    const saved=JSON.parse(await readFile((await (await downloaded).path())!,'utf8'));
    expect(saved.viewport.xMax-saved.viewport.xMin).toBeLessThan(project.viewport.xMax-project.viewport.xMin);
    expect(saved.datasets).toEqual(project.datasets);
   }
  }else{
   await expect(panel.getByRole('button',{name:'Save image',exact:true})).toBeInViewport();
  }
  await page.screenshot({path:info.outputPath(`${name.replace(' ','-')}.png`)});
  await panel.getByRole('button',{name:'Collapse panel',exact:true}).click();
  await expect(chart).toBeVisible();
  await expect(panel).toHaveAttribute('data-docked','true');
  await panel.getByRole('button',{name:'Expand panel',exact:true}).click();
  await expect(panel).toHaveAttribute('data-docked','true');
  if(width===520){
   await expect(chart).toBeHidden();
  }else{
   const drag=panel.locator('.panel-header');
   const h=(await drag.boundingBox())!;
   await page.mouse.move(h.x+65,h.y+h.height/2);
   await page.mouse.down();
   await page.mouse.move(h.x-65,h.y+h.height/2,{steps:5});
   await page.mouse.up();
   await expect(panel).toHaveAttribute('data-docked','false');
   await expect.poll(async()=>Math.round((await chart.boundingBox())!.width)).toBe(width);
   await drag.press('Escape');
   await expect(panel).toHaveAttribute('data-docked','true');
  }
  await panel.getByRole('button',{name:'Close',exact:true}).click();
  await expect(chart).toBeVisible();
  await expect.poll(async()=>Math.round((await chart.boundingBox())!.width)).toBe(width);
 }
});

test('remembered maximum dock width leaves at least 320px for the live plot',async({page})=>{
 await page.setViewportSize({width:840,height:600});
 await page.addInitScript(()=>{
  localStorage.setItem('apio.settings',JSON.stringify({language:'en'}));
  localStorage.setItem('apio.panel.width','520');
 });
 await page.goto('/');
 const project=addPairs(createProject(),[{x:0,y:1},{x:1,y:3}],'Sample');
 await page.locator('input[type=file]').setInputFiles({name:'sample.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('header').getByRole('button',{name:'Graph properties',exact:true}).click();
 const panel=page.locator('.graph-properties'),chart=page.getByTestId('chart');
 await expect.poll(async()=>Math.round((await chart.boundingBox())!.width)).toBe(320);
 await expect.poll(async()=>Math.round((await panel.boundingBox())!.width)).toBe(520);
 await page.setViewportSize({width:839,height:600});
 await expect(chart).toBeHidden();
 await page.setViewportSize({width:900,height:600});
 await expect.poll(async()=>Math.round((await chart.boundingBox())!.width)).toBe(380);
 expect(await page.evaluate(()=>localStorage.getItem('apio.panel.width'))).toBe('520');
});