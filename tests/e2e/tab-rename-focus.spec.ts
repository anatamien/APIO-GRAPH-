import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

for(const key of ['Enter','Escape'] as const)test(`keyboard rename with ${key} restores tab focus and navigation`,async({page})=>{
 const tabs=['One','Two','Three'].map(label=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[0].id,tabs}));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Keyboard.aph',mimeType:'application/zip',buffer:bytes});
 const one=page.getByRole('tab',{name:'One',exact:true}),two=page.getByRole('tab',{name:'Two',exact:true});
 await expect(one).toHaveAttribute('aria-selected','true');
 await one.press('ArrowRight');
 await expect(two).toBeFocused();
 await two.press('F2');
 const input=page.locator('.tab-rename');
 await input.fill('Renamed');
 await input.press(key);
 const result=key==='Enter'?page.getByRole('tab',{name:'Renamed',exact:true}):two;
 await expect(result).toBeFocused();
 await page.keyboard.press('ArrowRight');
 await expect(page.getByRole('tab',{name:'Three',exact:true})).toHaveAttribute('aria-selected','true');
});
