import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('inline tab rename waits for IME composition before committing to the project',async({page})=>{
 const tabs=['One','Two'].map(label=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[0].id,tabs}));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Keyboard.aph',mimeType:'application/zip',buffer:bytes});
 const one=page.getByRole('tab',{name:'One',exact:true});
 await expect(one).toHaveAttribute('aria-selected','true');
 await one.press('F2');
 const field=page.locator('.tab-rename');
 await field.fill('New label');
 for(const key of ['Enter','Escape']){
  await field.dispatchEvent('keydown',{key,isComposing:true,bubbles:true,cancelable:true});
  await expect(field).toBeFocused();
 }
 await field.press('Enter');
 await expect(page.getByRole('tab',{name:'New label',exact:true})).toBeFocused();
});
