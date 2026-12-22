import {expect,test} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';

test('invalid export size hides the preview and explains the limit before saving', async ({page}) => {
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const width=panel.getByLabel('Width',{exact:true});
 const preview=panel.getByRole('img',{name:'Preview',exact:true});
 await expect(preview).toBeVisible();
 await width.fill('1');
 await width.press('Tab');
 await expect(panel.getByRole('alert')).toContainText(/100.30000 px/,{timeout:1500});
 await expect(preview).toHaveCount(0);
 await width.fill('1200');
 await width.press('Tab');
 await expect(panel.getByRole('alert')).toHaveCount(0);
 await expect(preview).toBeVisible();
});
