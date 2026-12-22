import {test,expect} from '@playwright/test';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('graph switcher keeps keyboard focus inside until dismissal',async({page})=>{
 const tabs=['First graph','Last graph'].map(label=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[0].id,tabs}));
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Switcher.aph',mimeType:'application/zip',buffer:bytes});
 const opener=page.getByRole('button',{name:'All open graphs',exact:true});
 await opener.click();
 const search=page.getByRole('textbox',{name:'Find graph'});
 await expect(search).toBeFocused();
 await page.keyboard.press('Shift+Tab');
 await expect(page.getByRole('option',{name:'Last graph',exact:true})).toBeFocused();
 await page.keyboard.press('Tab');
 await expect(search).toBeFocused();
 await search.fill('not a graph');
 await page.keyboard.press('Tab');
 await expect(search).toBeFocused();
 await page.keyboard.press('Escape');
 await expect(opener).toBeFocused();
 await expect(page.getByRole('dialog',{name:'All open graphs'})).toHaveCount(0);
});
