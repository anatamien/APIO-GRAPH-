import {expect,test,type Page} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {addPairs,createProject,makeObject,type ProjectDocument} from '../../src/domain/model';

const make=()=>{
 const p=addPairs(createProject(),[{x:1,y:2},{x:2,y:4},{x:3,y:9}],'S');
 p.axes.x.label='Diffraction angle, 2\u03b8 (\u00b0)';p.axes.x.unit='\u00b0';
 p.axes.y.label='Intensit\u00e9 int\u00e9gr\u00e9e, I (cps\u00b7\u00c5\u207b\u00b9)';p.axes.y.unit='cps\u00b7\u00c5\u207b\u00b9';p.axes.y.labelSizePt=18;
 const label=makeObject('text',[{mode:'page',pageX:.30,pageY:.30}],'');
 label.text=[{text:'d',baseline:'normal',italic:false,bold:false},{text:'001',baseline:'sub',italic:false,bold:false},
 {text:' = 14.1 \u00c5, R',baseline:'normal',italic:false,bold:false},{text:'2',baseline:'super',italic:false,bold:false}];
 p.objects.push(label);return p;
};
async function opened(page:Page,p:ProjectDocument,checkHint=false){
 await page.goto('/');
 await page.locator('input[type=file]').first().setInputFiles({name:'scientific.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 if(checkHint){
  await page.locator('[data-axis-label=y]').click();
  const inspector=page.locator('.inspector');
  const hint='To show the unit on the graph and in exported images, include it in the label.';
  await expect(inspector.getByText(hint)).toBeVisible();
  await expect(inspector.getByRole('textbox',{name:'Unit',exact:true})).toHaveAccessibleDescription(hint);
  const body=inspector.locator('.panel-body');
  expect(await body.evaluate(el=>el.scrollWidth-el.clientWidth)).toBeLessThanOrEqual(1);
 }
 await page.locator('header').getByRole('button',{name:'Export',exact:true}).click();
 const panel=page.locator('.export-panel');
 await panel.getByLabel('Format',{exact:true}).selectOption('svg');
 await panel.getByLabel('Size in',{exact:true}).selectOption('mm');
 await panel.getByLabel('DPI',{exact:true}).selectOption('300');
 await panel.getByLabel('Lock aspect ratio',{exact:true}).uncheck();
 await panel.getByLabel('Width',{exact:true}).fill('190.5');
 await panel.getByLabel('Height',{exact:true}).fill('152.4');
 await panel.getByLabel('Height',{exact:true}).press('Tab');
 const fallback=panel.getByLabel('Continue with the system monospace font',{exact:true});
 if(await fallback.count())await fallback.check();
 await expect(panel.locator('.export-preview-slot')).toHaveAttribute('aria-busy','false');
 await expect(panel.locator('.export-file-summary')).toContainText(/SVG.*190\.5.*152\.4 mm/);
 return panel;
}
test('compact print SVG retains Unicode and styled indices, while a genuinely clipped label is refused',async({page,context})=>{
 await context.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',largeUI:true})));
 await page.setViewportSize({width:520,height:360});
 const valid=await opened(page,make(),true);
 const [download]=await Promise.all([page.waitForEvent('download'),valid.getByRole('button',{name:'Save image',exact:true}).click()]);
 const text=await readFile((await download.path())!,'utf8');
 expect(text).toContain('width="190.5mm" height="152.4mm" viewBox="0 0 720 576"');
 expect(text).toContain('Diffraction angle, 2\u03b8');
 expect(text).toContain('cps\u00b7\u00c5\u207b\u00b9');
 const labels=await page.evaluate(svg=>{
  const doc=new DOMParser().parseFromString(svg,'image/svg+xml');
  const axis=doc.querySelector('[data-axis-label=y]');
  const spans=[...doc.querySelectorAll('tspan')].map(el=>[el.textContent,el.getAttribute('font-size'),el.getAttribute('y')]);
  return {axisText:axis?.textContent,rotation:axis?.getAttribute('transform'),spans};
 },text);
 expect(labels.axisText).toContain('Intensit\u00e9 int\u00e9gr\u00e9e');
 expect(labels.rotation).toContain('rotate(-90)');
 const normal=labels.spans.find(([s])=>s==='d')!;
 const sub=labels.spans.find(([s])=>s==='001')!;
 const sup=labels.spans.find(([s])=>s==='2')!;
 expect(Number(sub[1])).toBeLessThan(Number(normal[1]));
 expect(Number(sup[1])).toBeLessThan(Number(normal[1]));
 expect(Number(sub[2])).toBeGreaterThan(Number(normal[2]));
 expect(Number(sup[2])).toBeLessThan(Number(normal[2]));
 const tooLong=make();
 tooLong.axes.y.label='Peak intensity at the diffraction maximum '.repeat(5);
 const second=await context.newPage();
 await second.setViewportSize({width:520,height:360});
 const invalid=await opened(second,tooLong);
 const denied:string[]=[];
 second.on('download',d=>denied.push(d.suggestedFilename()));
 await invalid.getByRole('button',{name:'Save image',exact:true}).click();
 await expect(invalid.getByRole('alert')).toContainText('Peak intensity at the diffraction maximum');
 expect(denied).toEqual([]);
});
