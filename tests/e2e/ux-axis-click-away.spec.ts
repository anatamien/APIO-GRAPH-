import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';
test('clicking another axis commits its preceding inline axis edit and selects the clicked axis',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'dark',density:'standard'})));
 const p=addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],'Signal');
 await page.goto('/');
 await page.locator('input[type=file]').first().setInputFiles({name:'Axis title.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 const x=page.locator('[data-axis-label=x]'),y=page.locator('[data-axis-label=y]');
 await x.dblclick();
 const edit=page.locator('.inline-axis input');
 await edit.fill('Temperature');
 await y.click();
 await expect(x).toHaveText('Temperature');
 await expect(edit).toHaveCount(0);
 await expect(page.locator('.inspector h2')).toHaveText('Label Y');
});
