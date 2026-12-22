import {expect,test} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,addPairs} from '../../src/domain/model';

test('canceling a new export does not keep the older success notification',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const notice=panel.locator('.export-file-notice');
 await panel.getByLabel('Format',{exact:true}).selectOption('svg');
 const sub=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await sub.count())await sub.check();
 await expect(panel.locator('.export-preview-slot')).toHaveAttribute('aria-busy','false');
 const save=panel.getByRole('button',{name:'Save image',exact:true});
 const [first]=await Promise.all([page.waitForEvent('download'),save.click()]);
 expect(await readFile((await first.path())!,'utf8')).toContain('<svg');
 await expect(notice).toHaveText('Image saved');
 await page.evaluate(()=>{
  const Native=window.Worker;
  window.Worker=class extends Native{postMessage(){}};
 });
 await save.click();
 const cancel=panel.getByRole('button',{name:'Cancel',exact:true});
 await expect(cancel).toBeVisible();
 await expect(notice).not.toHaveText('Image saved',{timeout:1500});
 await cancel.click();
 await expect(save).toBeVisible();
 await expect(notice).not.toHaveText('Image saved');
});
