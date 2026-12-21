import {expect,test} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';

test('keyboard cancel returns to Save image and a retry downloads SVG',async({page},info)=>{
 await page.setViewportSize({width:520,height:360});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 await panel.getByLabel('Format',{exact:true}).selectOption('svg');
 const fallback=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await fallback.count())await fallback.check();
 await expect(panel.locator('.export-preview-slot')).toHaveAttribute('aria-busy','false');
 await page.evaluate(()=>{
  const NativeWorker=window.Worker;
  let next=true;
  window.Worker=class extends NativeWorker{
   postMessage(...args:[message:unknown, options?:StructuredSerializeOptions|Transferable[]]){
    if(next){next=false;return}
    Reflect.apply(NativeWorker.prototype.postMessage,this,args);
   }
  };
 });
 const save=panel.getByRole('button',{name:'Save image',exact:true});
 await save.focus();
 await page.keyboard.press('Enter');
 await page.keyboard.press('Tab');
 await expect(panel.getByRole('button',{name:'Cancel',exact:true})).toBeFocused();
 await page.screenshot({path:info.outputPath('pending-cancel.png')});
 await page.keyboard.press('Enter');
 await expect(save).toBeFocused();
 const pending=page.waitForEvent('download');
 await page.keyboard.press('Enter');
 expect((await pending).suggestedFilename()).toMatch(/\.svg$/i);
 await expect(save).toBeFocused();
 await page.screenshot({path:info.outputPath('saved-retry.png')});
});
