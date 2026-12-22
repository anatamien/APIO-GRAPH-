import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';
import {setPlotKind} from '../../src/domain/seriesPlots';

for(const [width,language] of [[520,'ru'],[1100,'en']] as const){
 test(`stem has a distinct legend key at ${width}px (${language})`,async({page})=>{
  await page.setViewportSize({width,height:660});
  await page.addInitScript(lang=>localStorage.setItem('apio.settings',JSON.stringify({language:lang})),language);
  const imported=addPairs(addPairs(createProject(),[{x:0,y:1},{x:1,y:2}],'Line'),[{x:0,y:3},{x:1,y:4}],'Stem');
  const [line,stem]=imported.series;
  const p=setPlotKind(imported,stem.id,'stem');
  await page.goto('/');
  await page.locator('input[type=file]').first().setInputFiles({name:'legend.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
  const chart=page.getByTestId('chart');
  await expect(chart.locator('[data-plot-kind="stem"] path[data-plot-path]')).toBeVisible();
  const legend=chart.locator('[data-target="legend"]'),left=legend.locator(`[data-target="series:${line.id}"]`),right=legend.locator(`[data-target="series:${stem.id}"]`);
  await expect(left.getByText('Line')).toBeVisible();
  await expect(right.getByText('Stem')).toBeVisible();
  await expect(left.locator('line')).toHaveAttribute('x2','26');
  await expect(right.locator('line')).toHaveCount(0);
  await expect(right.locator('path')).toHaveAttribute('d','M4 5H22M13 5V-5');
 });
}
