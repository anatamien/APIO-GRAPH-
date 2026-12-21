import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';

for(const linked of [false,true])test('line recoloring handles marker outline; linked=' + linked, async({page},info)=>{
 await page.setViewportSize({width:520,height:360});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',largeUI:true})));
 const project=addPairs(createProject(),[{x:0,y:1},{x:1,y:3}],'Sample');
 const series=project.series[0];
 series.mode='line-points';
 series.style={...series.style,stroke:'#224466',markerStroke:linked?'#224466':'#884422',markerVisible:true};
 project.editor.showPointMarkers=true;
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'contrast.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('header').getByRole('button',{name:'Graph properties',exact:true}).click();
 const pane=page.locator('.graph-properties');
 const line=pane.locator('.color-picker input[type=color]').first();
 const outline=pane.locator('.marker-settings .color-picker input[type=color]').last();
 await expect(line).toHaveValue('#224466');
 await expect(outline).toHaveValue(linked?'#224466':'#884422');
 await line.fill('#345678');
 await outline.scrollIntoViewIfNeeded();
 await page.screenshot({path:info.outputPath('marker-outline.png')});
 await expect(outline).toHaveValue(linked?'#345678':'#884422',{timeout:1000});
});
