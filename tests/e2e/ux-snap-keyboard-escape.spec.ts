import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';
test('overlapping snap readouts support reverse cycling and Escape releases Tab',async({page})=>{
 const points=[{x:2,y:2},{x:8,y:8}];
 const p=['First','Second','Third'].reduce((p,name)=>addPairs(p,points,name),createProject());
 p.legend.visible=false;
 for(const s of p.series){s.mode='line-points';s.style.markerVisible=true}
 await page.goto('/');
 await page.locator('input[type=file]').first().setInputFiles({name:'Overlapping.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 const point=page.locator('[data-point="'+p.datasets[2].points[0].id+'"]');
 await point.hover();
 const tip=page.getByRole('tooltip');
 await expect(tip).toContainText('1/3');
 const first=await tip.locator('strong').textContent();
 await page.keyboard.press('Tab');
 await expect(tip).toContainText('2/3');
 await page.keyboard.press('Shift+Tab');
 await expect.soft(tip.locator('strong')).toHaveText(first!);
 await page.keyboard.press('Escape');
 await expect(tip).toHaveCount(0);
 await page.keyboard.press('Tab');
 expect(await page.evaluate(()=>document.activeElement?.tagName)).not.toBe('BODY');
});
