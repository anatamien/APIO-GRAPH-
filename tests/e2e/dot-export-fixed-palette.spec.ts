import {expect,test} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,addPairs} from '../../src/domain/model';

test('strict black and white explains the fixed background without discarding the chosen color',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'S');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const color=panel.getByRole('button',{name:'Background #C62828',exact:true});
 const mode=panel.getByLabel('Color mode',{exact:true});
 await color.click();
 await mode.selectOption('strict-bw');
 await expect(color).toHaveCount(0,{timeout:1500});
 await expect(panel.getByText('Strict black & white uses a white background for opaque images.')).toBeVisible();
 const fallback=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await fallback.count())await fallback.check();
 async function pixel(){
  await expect(panel.locator('.export-preview-slot')).toHaveAttribute('aria-busy','false');
  const [download]=await Promise.all([page.waitForEvent('download'),panel.getByRole('button',{name:'Save image',exact:true}).click()]);
  const bytes=await readFile((await download.path())!);
  expect(download.suggestedFilename()).toMatch(/\.png$/);
  return await page.evaluate(async data=>{
    const b=await createImageBitmap(new Blob([new Uint8Array(data)],{type:'image/png'}));
    const c=document.createElement('canvas');c.width=c.height=1;
    const ctx=c.getContext('2d')!;ctx.drawImage(b,0,0);b.close();
    return [...ctx.getImageData(0,0,1,1).data];
  },[...bytes]);
 }
 expect(await pixel()).toEqual([255,255,255,255]);
 await mode.selectOption('original');
 await expect(color).toHaveClass(/selected/);
 expect(await pixel()).toEqual([198,40,40,255]);
});
