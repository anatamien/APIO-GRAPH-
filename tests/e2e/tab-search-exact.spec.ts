import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('graph search Enter selects an exact match but never guesses between partial matches',async({page})=>{
 const tabs=['Nickel high pH','Nickel','Cobalt'].map(label=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[2].id,tabs}));
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Search.aph',mimeType:'application/zip',buffer:bytes});
 await expect(page.getByRole('tab',{name:'Cobalt',exact:true})).toHaveAttribute('aria-selected','true');
 await page.getByRole('button',{name:'All open graphs'}).click();
 const search=page.getByRole('textbox',{name:'Find graph'});
 await search.fill('Nickel');
 await search.press('Enter');
 await expect(page.getByRole('tab',{name:'Nickel',exact:true})).toHaveAttribute('aria-selected','true');
 await page.getByRole('button',{name:'All open graphs'}).click();
 await search.fill('Nick');
 await search.press('Enter');
 await expect(search).toBeFocused();
 await expect(page.getByRole('option')).toHaveCount(2);
 await search.press('ArrowDown');
 await page.keyboard.press('Enter');
 await expect(page.getByRole('tab',{name:'Nickel high pH',exact:true})).toBeFocused();
});
