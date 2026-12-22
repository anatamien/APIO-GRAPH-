import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';
test('point readout with a long series name stays within a narrow chart',async({page})=>{
 await page.setViewportSize({width:520,height:480});
 const p=addPairs(createProject(),[{x:1,y:1},{x:9,y:5}],'ExtremelyLongScientificInstrumentRunIdentifier'.repeat(5));
 p.viewport={xMin:0,xMax:10,yMin:0,yMax:10};
 p.legend.visible=false;
 p.series[0].mode='line-points';p.series[0].style.markerVisible=true;
 await page.goto('/');
 await page.locator('input[type=file]').first().setInputFiles({name:'Point readout.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('[data-point="'+p.datasets[0].points[1].id+'"]').hover();
 const tip=page.getByRole('tooltip');
 await expect(tip).toContainText('X 9');
 if(process.env.APIO_TOOLTIP_SHOT)await page.screenshot({path:process.env.APIO_TOOLTIP_SHOT});
 const box=(await tip.boundingBox())!,chart=(await page.getByTestId('chart').boundingBox())!;
 expect(box.x).toBeGreaterThanOrEqual(chart.x);
 expect(box.x+box.width).toBeLessThanOrEqual(chart.x+chart.width);
 expect(await tip.evaluate(el=>el.scrollWidth)).toBeLessThanOrEqual(await tip.evaluate(el=>el.clientWidth));
});
