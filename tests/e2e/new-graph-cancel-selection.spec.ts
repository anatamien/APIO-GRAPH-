import {test,expect} from '@playwright/test';
import {addPairs,createProject,makeObject} from '../../src/domain/model';

test('cancelling a new graph draft preserves selection in the current graph',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings','{"language":"en"}'));
 const original=addPairs(createProject(),[{x:2,y:3},{x:6,y:7}],'Original');
 const object=makeObject('text',[{mode:'data',x:4,y:5}],'Keep selected');
 original.objects=[object];
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'Keep.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(original))});
 const chart=page.getByTestId('chart');
 await expect(chart).toBeVisible();
 await chart.getByText('Keep selected',{exact:true}).click();
 const selection=chart.locator('[data-selected-object="'+object.id+'"]');
 await expect(selection).toHaveCount(1);
 await page.locator('.new-project-button').click();
 const draft=page.locator('.import-panel');
 await draft.locator('textarea').fill('X;Y\n1;2\n3;4');
 await draft.getByRole('button',{name:'Cancel',exact:true}).click();
 await expect(draft).toHaveCount(0);
 await expect(page.getByRole('tab',{name:'Keep.aph',exact:true})).toHaveAttribute('aria-selected','true');
 await expect(selection).toHaveCount(1);
});
