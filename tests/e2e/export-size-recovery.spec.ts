import {expect,test} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';

test('correcting an export dimension removes the obsolete size warning',async({page},info)=>{
 await page.setViewportSize({width:520,height:360});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const width=panel.getByLabel('Width',{exact:true});
 await width.fill('1');
 await width.press('Tab');
 await panel.getByRole('button',{name:'Save image',exact:true}).click();
 await expect(panel.getByRole('alert')).toContainText(/100.30000 px/);
 await page.screenshot({path:info.outputPath('size-error.png')});
 await width.fill('1200');
 await width.press('Tab');
 await expect(panel.getByRole('alert')).toHaveCount(0);
 await page.screenshot({path:info.outputPath('size-recovered.png')});
});
