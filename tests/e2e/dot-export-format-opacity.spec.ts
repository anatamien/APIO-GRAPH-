import {expect,test} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,addPairs} from '../../src/domain/model';

test('JPEG shows effective opacity without losing PNG transparency', async ({page}) => {
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const format=panel.getByLabel('Format',{exact:true});
 const transparency=panel.getByRole('checkbox',{name:'Transparent background'});
 const save=panel.getByRole('button',{name:'Save image',exact:true});
 const fallback=panel.getByRole('checkbox',{name:'Continue with the system monospace font'});
 if(await fallback.count())await fallback.check();
 async function download(){
  const [d]=await Promise.all([page.waitForEvent('download'),save.click()]);
  return {name:d.suggestedFilename(),bytes:await readFile((await d.path())!)};
 }
 await format.selectOption('png');
 await transparency.check();
 await format.selectOption('jpeg');
 await expect(transparency).not.toBeChecked({timeout:1200});
 await expect(transparency).toBeDisabled();
 await expect(panel.getByText(/JPEG requires an opaque background/)).toBeVisible();
 const jpeg=await download();
 expect(jpeg.name).toMatch(/\.jpe?g$/i);
 expect([...jpeg.bytes.subarray(0,2)]).toEqual([255,216]);
 await format.selectOption('png');
 await expect(transparency).toBeEnabled();
 await expect(transparency).toBeChecked();
 const png=await download();
 expect(png.name).toMatch(/\.png$/i);
 const alpha=await page.evaluate(async data=>{
  const bitmap=await createImageBitmap(new Blob([new Uint8Array(data)],{type:'image/png'}));
  const c=document.createElement('canvas');c.width=c.height=1;
  const ctx=c.getContext('2d')!;ctx.drawImage(bitmap,0,0);bitmap.close();
  return ctx.getImageData(0,0,1,1).data[3];
 },[...png.bytes]);
 expect(alpha).toBe(0);
});
