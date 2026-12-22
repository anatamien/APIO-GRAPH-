import {readFile} from 'node:fs/promises';
import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';

for(const [width,height] of [[900,650],[520,360]])test(`toolbar panel keyboard focus and real PNG download ${width}x${height}`,async({page},info)=>{
 await page.setViewportSize({width,height});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 const project=addPairs(createProject(),[{x:0,y:1},{x:1,y:3},{x:2,y:5}],'Sample');
 await page.locator('input[type=file]').setInputFiles({name:'sample.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 const header=(name:string)=>page.locator('header').getByRole('button',{name,exact:true});
 const properties=header('Graph properties'),exporter=header('Export'),props=page.locator('.graph-properties'),exp=page.locator('.export-panel');
 await properties.press('Enter');
 await expect(props.locator(':focus')).toHaveCount(1);
 await page.screenshot({path:info.outputPath('properties-focused.png')});
 await props.getByRole('button',{name:'Close',exact:true}).press('Enter');
 await expect(props).toHaveCount(0);
 await expect(properties).toBeFocused();
 await properties.click();
 await expect(properties).toBeFocused();
 await props.getByRole('button',{name:'Close',exact:true}).click();
 await exporter.press('Enter');
 await expect(exp.getByLabel('Format',{exact:true})).toBeFocused();
 await expect(exp.locator('.export-preview')).toBeVisible();
 await page.screenshot({path:info.outputPath('export-format-focused.png')});
 const pending=page.waitForEvent('download');
 await exp.getByRole('button',{name:'Save image',exact:true}).press('Enter');
 const dl=await pending;
 expect(dl.suggestedFilename()).toBe('chart.png');
 expect((await readFile((await dl.path())!)).subarray(0,8).toString('hex')).toBe('89504e470d0a1a0a');
 await expect(exp.getByRole('button',{name:'Save image',exact:true})).toBeFocused();
 await expect(exp).toBeVisible();
 await page.screenshot({path:info.outputPath('export-save-focused.png')});
 const again=page.waitForEvent('download');
 await exp.getByRole('button',{name:'Save image',exact:true}).press('Enter');
 // Export settings are intentionally disabled while rendering. Use a
 // reachable panel control to check that completion never steals focus.
 const close=exp.getByRole('button',{name:'Close',exact:true});
 await close.focus();
 const repeated=await again;
 await expect(close).toBeFocused();
 expect((await readFile((await repeated.path())!)).subarray(0,8).toString('hex')).toBe('89504e470d0a1a0a');
 await exporter.press('Enter');
 await expect(exp.getByLabel('Format',{exact:true})).toBeFocused();
 await exp.getByRole('button',{name:'Close',exact:true}).press('Enter');
 await expect(exp).toHaveCount(0);
 await expect(exporter).toBeFocused();
});
