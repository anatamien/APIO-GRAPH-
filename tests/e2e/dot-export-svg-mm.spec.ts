import {test,expect} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,addPairs} from '../../src/domain/model';

test('physical SVG export keeps millimeter dimensions in the downloaded document',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Measurements');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'fixture.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 await panel.getByLabel('Format',{exact:true}).selectOption('svg');
 await panel.getByLabel('Size in',{exact:true}).selectOption('mm');
 await panel.getByLabel('DPI',{exact:true}).selectOption('300');
 await panel.getByLabel('Lock aspect ratio',{exact:true}).uncheck();
 await panel.getByLabel('Width',{exact:true}).fill('177.8');
 await panel.getByLabel('Height',{exact:true}).fill('127');
 await panel.getByLabel('Height',{exact:true}).press('Tab');
 const summary=panel.locator('.export-file-summary');
 await expect(summary).toContainText(/SVG.*177\.8.*127 mm/,{timeout:1500});
 await expect(summary).not.toContainText('300 DPI');
 const fallback=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await fallback.count())await fallback.check();
 const [download]=await Promise.all([page.waitForEvent('download'),panel.getByRole('button',{name:'Save image',exact:true}).click()]);
 const file=await readFile((await download.path())!,'utf8');
 expect(file).toContain('width="177.8mm" height="127mm" viewBox="0 0 672 480"');
 await panel.getByLabel('Format',{exact:true}).selectOption('png');
 await expect(summary).toContainText(/PNG.*2100.*1500 px.*300 DPI/);
});
