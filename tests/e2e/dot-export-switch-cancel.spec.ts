import {expect,test} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {addPairs,createProject} from '../../src/domain/model';

test('switching graphs aborts an unfinished export without polluting the next save',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 for(const [title,format,dpi] of [['Alpha','svg',150],['Beta','png',300]] as const){
  const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],title);
  p.project.title=title;
  p.extensions.exportProfile={format,mode:'original',dpi,quality:92,transparent:false};
  await page.locator('input[type=file]').setInputFiles({name:title+'.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
  await expect(page.getByRole('tab',{name:title+'.aph',exact:true})).toHaveAttribute('aria-selected','true');
 }
 const select=(title:string)=>page.getByRole('tab',{name:title+'.aph',exact:true}).click();
 const panel=page.locator('.export-panel');
 const open=async(format:string,dpi:string)=>{
  await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
  await expect(panel.getByLabel('Format',{exact:true})).toHaveValue(format);
  await expect(panel.getByLabel('DPI',{exact:true})).toHaveValue(dpi);
  const fallback=panel.getByLabel('Continue with the system monospace font',{exact:true});
  if(await fallback.count())await fallback.check();
  await expect(panel.locator('.export-preview-slot')).toHaveAttribute('aria-busy','false');
 };
 const downloads:string[]=[];
 page.on('download',d=>downloads.push(d.suggestedFilename()));
 await select('Alpha');
 await open('svg','150');
 await page.evaluate(()=>{
  const Native=window.Worker;
  let stall=true;
  const helper=window as unknown as {releaseExport?:()=>void};
  window.Worker=class extends Native{
   postMessage(...args:[message:unknown, options?:StructuredSerializeOptions|Transferable[]]){
    if(stall){stall=false;helper.releaseExport=()=>Reflect.apply(Native.prototype.postMessage,this,args);return;}
    Reflect.apply(Native.prototype.postMessage,this,args);
   }
  };
 });
 const save=panel.getByRole('button',{name:'Save image',exact:true});
 await save.click();
 await expect(panel.getByRole('button',{name:'Cancel',exact:true})).toBeVisible();
 await select('Beta');
 await expect(panel).toHaveCount(0);
 await page.evaluate(()=>(window as unknown as {releaseExport:()=>void}).releaseExport());
 await open('png','300');
 const notice=panel.locator('.export-file-notice');
 await expect(notice).not.toHaveText('Image saved');
 expect(downloads).toEqual([]);
 const [beta]=await Promise.all([page.waitForEvent('download'),save.click()]);
 expect(beta.suggestedFilename()).toBe('Beta.png');
 const png=await readFile((await beta.path())!);
 expect(png.subarray(0,8).toString('hex')).toBe('89504e470d0a1a0a');
 await expect(notice).toHaveText('Image saved');
 await select('Alpha');
 await open('svg','150');
 const [alpha]=await Promise.all([page.waitForEvent('download'),save.click()]);
 expect(alpha.suggestedFilename()).toBe('Alpha.svg');
 const svg=await readFile((await alpha.path())!,'utf8');
 expect(svg).toContain('<svg');
 expect(svg).toContain('Alpha');
 expect(svg).not.toContain('Beta');
 expect(downloads).toEqual(['Beta.png','Alpha.svg']);
});
