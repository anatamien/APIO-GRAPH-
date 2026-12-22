import {test,expect} from '@playwright/test';
import {createProject,addPairs} from '../../src/domain/model';

test('a malformed standalone APH explains the error and a corrected file can be reopened',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings','{"language":"en"}'));
 const graph=addPairs(createProject(),[{x:1,y:2},{x:2,y:5}],'Keep');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Keep.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(graph))});
 const keep=page.getByRole('tab',{name:'Keep.aph',exact:true});
 await expect(keep).toHaveAttribute('aria-selected','true');
 const open=page.locator('header').getByRole('button',{name:'Open',exact:true});
 const pick=async(buffer:Buffer)=>{
  const pending=page.waitForEvent('filechooser');
  await open.click();
  await (await pending).setFiles({name:'Broken.aph',mimeType:'application/json',buffer});
 };
 await pick(Buffer.from('{"schemaVersion":'));
 const alert=page.getByRole('alertdialog');
 await expect(alert).toContainText('The file does not contain a valid APH project. Current graphs are preserved.');
 await expect(keep).toHaveAttribute('aria-selected','true');
 await alert.getByRole('button',{name:'Close',exact:true}).click();
 await expect(open).toBeFocused();
 const corrected=addPairs(createProject(),[{x:4,y:8},{x:6,y:9}],'Corrected');
 await pick(Buffer.from(JSON.stringify(corrected)));
 await expect(page.getByRole('tab',{name:'Broken.aph',exact:true})).toHaveAttribute('aria-selected','true');
 await expect(page.getByRole('tab')).toHaveCount(2);
});
