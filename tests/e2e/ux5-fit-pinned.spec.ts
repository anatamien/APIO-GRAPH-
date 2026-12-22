import {test,expect} from '@playwright/test';
import {createProject,makeObject} from '../../src/domain/model';
test('page-pinned object must not be reported as a manual tick range failure', async ({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'dark',density:'standard'})));
 const p=createProject();
 p.axes.x.tickMode='manual'; p.axes.x.tickStep=2;
 p.legend.visible=false;
 p.objects.push(makeObject('text',[{mode:'page',pageX:.4,pageY:.4}],'Fixed page label'));
 await page.goto('/');
 await page.locator('input[type=file]').first().setInputFiles({name:'Pinned label.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await expect(page.getByText('Fixed page label',{exact:true})).toBeVisible();
 await page.locator('header').getByRole('button',{name:'Fit all',exact:true}).click();
 await expect(page.getByText(/explicit tick step cannot support this range/)).toHaveCount(0);
});

test('fit all keeps the warning for a genuinely unrepresentable manual tick range', async ({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'dark',density:'standard'})));
 const p=createProject();
 p.axes.x.tickMode='manual'; p.axes.x.tickStep=2;
 p.legend.visible=false;
 p.objects.push(makeObject('text',[{mode:'data',x:2,y:4}],'Nearby'),makeObject('text',[{mode:'data',x:100000,y:6}],'Far outside the view'));
 await page.goto('/');
 await page.locator('input[type=file]').first().setInputFiles({name:'Wide labels.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await expect(page.getByText('Nearby',{exact:true})).toBeVisible();
 await page.locator('header').getByRole('button',{name:'Fit all',exact:true}).click();
 await expect(page.getByText(/explicit tick step cannot support this range/)).toBeVisible();
});
