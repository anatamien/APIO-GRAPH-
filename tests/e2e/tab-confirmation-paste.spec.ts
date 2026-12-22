import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('paste during an unsaved-tab confirmation does not open import behind it',async({page})=>{
 const tabs=['One','Two'].map(label=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[0].id,tabs}));
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Confirm.aph',mimeType:'application/zip',buffer:bytes});
 const one=page.getByRole('tab',{name:'One',exact:true});
 await expect(one).toBeVisible();
 await one.press('F2');
 const field=page.locator('.tab-rename');
 await field.fill('Edited');
 await field.press('Enter');
 await page.locator('.document-tab[data-active=true] .tab-close').click();
 const dialog=page.locator('.modal-backdrop [role=dialog]');
 const cancel=dialog.getByRole('button',{name:'Cancel',exact:true});
 await expect(cancel).toBeVisible();
 await dialog.evaluate(el=>{
  const clipboardData=new DataTransfer();
  clipboardData.setData('text/plain','x y\n1 2\n3 4');
  (el.ownerDocument.activeElement??el).dispatchEvent(new ClipboardEvent('paste',{clipboardData,bubbles:true,cancelable:true}));
 });
 await cancel.click();
 await expect(page.getByRole('tab',{name:'Edited',exact:true})).toBeVisible();
 await expect(page.locator('.import-panel')).toHaveCount(0);
 // Once the modal is dismissed paste is available normally.
 await page.evaluate(()=>{
  const clipboardData=new DataTransfer();
  clipboardData.setData('text/plain','x y\n1 2\n3 4');
  document.activeElement?.dispatchEvent(new ClipboardEvent('paste',{clipboardData,bubbles:true,cancelable:true}));
 });
 await expect(page.locator('.import-panel')).toBeVisible();
});
