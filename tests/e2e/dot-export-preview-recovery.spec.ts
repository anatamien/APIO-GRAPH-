import {readFile} from 'node:fs/promises';
import {expect,test} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';

for(const recovery of ['retry','format'] as const) test(`successful preview recovery via ${recovery} clears a transient rendering alert`,async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 if(recovery==='retry')p.extensions.exportProfile={format:'svg',mode:'original',dpi:96,quality:92,transparent:false};
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.evaluate(()=>{
  const Native=window.Worker;
  let fail=true;
  window.Worker=class extends Native {
   postMessage(...args:[message:unknown, options?:StructuredSerializeOptions|Transferable[]]){
    if(fail){fail=false;queueMicrotask(()=>this.dispatchEvent(new ErrorEvent('error',{message:'Transient preview error'})));return;}
    Reflect.apply(Native.prototype.postMessage,this,args);
   }
  };
 });
 await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 await expect(panel.getByRole('alert')).toContainText('Transient preview error');
 const format=panel.getByLabel('Format',{exact:true});
 if(recovery==='retry')await panel.getByRole('button',{name:'Retry',exact:true}).press('Enter',{timeout:1500});
 else await format.selectOption('svg');
 await expect(format).toHaveValue('svg');
 await expect(panel.locator('.export-preview')).toBeVisible();
 await expect(panel.getByRole('alert')).toHaveCount(0,{timeout:1500});
 if(recovery==='retry')await expect(panel.getByRole('button',{name:'Save image',exact:true})).toBeFocused();
 const substitute=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await substitute.count())await substitute.check();
 const [download]=await Promise.all([page.waitForEvent('download'),panel.getByRole('button',{name:'Save image',exact:true}).click()]);
 expect(download.suggestedFilename()).toMatch(/\.svg$/);
 expect(await readFile((await download.path())!,'utf8')).toContain('<svg');
});
