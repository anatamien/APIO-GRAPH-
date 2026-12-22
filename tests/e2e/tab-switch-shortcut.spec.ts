import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('Ctrl+Tab keeps keyboard tab navigation on the newly selected graph',async({page})=>{
 const tabs=['One','Two','Three'].map(label=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[0].id,tabs}));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Keyboard.aph',mimeType:'application/zip',buffer:bytes});
 const one=page.getByRole('tab',{name:'One',exact:true}),two=page.getByRole('tab',{name:'Two',exact:true}),three=page.getByRole('tab',{name:'Three',exact:true});
 await expect(one).toHaveAttribute('aria-selected','true');
 await one.focus();
 await page.keyboard.press('Control+Tab');
 await expect(two).toHaveAttribute('aria-selected','true');
 await expect(two).toBeFocused();
 await page.keyboard.press('ArrowRight');
 await expect(three).toBeFocused();
 await page.keyboard.press('Control+Shift+Tab');
 await expect(two).toBeFocused();
});
