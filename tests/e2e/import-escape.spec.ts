import {test,expect} from '@playwright/test';
import {addPairs,createProject,makeObject} from '../../src/domain/model';

test('Escape from a docked import field closes the draft and preserves the graph',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings','{"language":"en"}'));
 const original=addPairs(createProject(),[{x:2,y:3},{x:6,y:7}],'Original');
 original.objects=[makeObject('text',[{mode:'data',x:4,y:5}],'Keep the original annotation')];
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'original.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(original))});
 await expect(page.getByTestId('chart')).toBeVisible();
 const chart=await page.getByTestId('chart').innerHTML();
 const tabs=await page.getByRole('tab').allTextContents();
 const open=page.locator('header').getByRole('button',{name:'Import data',exact:true});
 const panel=page.locator('.import-panel');
 for(const field of ['textarea','select'] as const){
  await open.click();
  const draft=panel.locator('textarea');
  await draft.fill('X;Y\n100;200\n101;201');
  const control=panel.locator(field).first();
  await control.focus();
  await expect(control).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden({timeout:2200});
  await expect(open).toBeFocused({timeout:2200});
  expect(await page.getByTestId('chart').innerHTML()).toBe(chart);
  expect(await page.getByRole('tab').allTextContents()).toEqual(tabs);
 }
});