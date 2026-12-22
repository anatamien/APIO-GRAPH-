import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('active tab title and close button fit within the strip at 520px',async({page},info)=>{
 const tabs=Array.from({length:5},(_,i)=>{const label='Hydrothermal pretreatment XRD long title '+i+'.txt';return{id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}});
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[2].id,tabs}));
 await page.setViewportSize({width:520,height:360});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Narrow.aph',mimeType:'application/zip',buffer:bytes});
 await expect(page.getByRole('tab',{name:tabs[2].label,exact:true})).toHaveAttribute('aria-selected','true');
 await page.screenshot({path:info.outputPath('narrow-tabs.png')});
 const metrics=await page.locator('.tab-list').evaluate(el=>{
  const viewport=el.getBoundingClientRect();
  const active=el.querySelector('.document-tab[data-active=true]')!;
  const label=active.querySelector('.tab-base')!.getBoundingClientRect();
  const close=active.querySelector('.tab-close')!.getBoundingClientRect();
  return {labelPixels:Math.max(0,Math.min(label.right,viewport.right)-Math.max(label.left,viewport.left)),closePixels:Math.max(0,Math.min(close.right,viewport.right)-Math.max(close.left,viewport.left)),closeWidth:close.width,viewportWidth:viewport.width};
 });
 console.log(metrics);
 expect(metrics.labelPixels).toBeGreaterThanOrEqual(18);
 expect(metrics.closePixels).toBeGreaterThanOrEqual(metrics.closeWidth-1);
});
