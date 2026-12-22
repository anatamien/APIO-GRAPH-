import {expect,test} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';
test('restored custom export DPI appears in the dropdown',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 p.extensions.exportProfile={format:'png',mode:'original',dpi:200,quality:92,transparent:false};
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 const dpi=panel.getByLabel('DPI',{exact:true});
 await expect(panel).toContainText('200 DPI');
 await expect(dpi).toHaveValue('200');
});
