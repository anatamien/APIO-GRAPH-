import {readFile} from 'node:fs/promises';
import {expect,test} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';

test('pending export locks options until cancellation, then exports the newly selected format',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const format=panel.getByLabel('Format',{exact:true});
 const save=panel.getByRole('button',{name:'Save image',exact:true});
 await format.selectOption('png');
 const substitute=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await substitute.count())await substitute.check();
 await expect(panel.locator('.export-preview-slot')).toHaveAttribute('aria-busy','false');
 await page.evaluate(()=>{
  const Native=window.Worker;
  let block=true;
  window.Worker=class extends Native {
   postMessage(...args:[message:unknown, options?:StructuredSerializeOptions|Transferable[]]){
    if(block){block=false;return;}
    Reflect.apply(Native.prototype.postMessage,this,args);
   }
  };
 });
 await save.click();
 const cancel=panel.getByRole('button',{name:'Cancel',exact:true});
 await expect(cancel).toBeVisible();
 await expect(format).toBeDisabled({timeout:1500});
 await cancel.click();
 await expect(format).toBeEnabled();
 await format.selectOption('svg');
 const [download]=await Promise.all([page.waitForEvent('download'),save.click()]);
 expect(download.suggestedFilename()).toMatch(/\.svg$/);
 expect(await readFile((await download.path())!,'utf8')).toContain('<svg');
});
