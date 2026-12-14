import {test,expect} from '@playwright/test';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {analysisRunLabel} from './helpers';
import type {ProjectDocument} from '../../src/domain/model';

test('explicit Voigt controls require Gaussian instrument input and persist through apply and reopening',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await installXrdBridge(page);await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
 await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');const p=page.locator('.xrd-panel');
 await expect(p.getByLabel('Peak profile',{exact:true})).toBeVisible({timeout:1500});
 await p.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
 await p.getByLabel('Peak profile',{exact:true}).selectOption('voigt');
 await expect(p.getByLabel('Control individual parameters',{exact:true})).toBeChecked();
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();
 await expect(p).toContainText('Voigt requires an explicit Gaussian instrument function');
 await p.getByText('Refinement settings',{exact:true}).click();await p.getByLabel('Enter a Caglioti instrument function',{exact:true}).check();await p.getByLabel('W',{exact:true}).fill('.04');
 await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await p.getByRole('button',{name:'Add result',exact:true}).click();
 await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
 await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
 const saved=await page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);
 expect(saved.schemaVersion).toBe('1.9.0');expect(saved.calculations[0].algorithmVersion).toBe(4);
 expect(saved.datasets[0].points).toEqual(project.datasets[0].points);
 await page.locator('input[type=file]').first().setInputFiles({name:'Voigt.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});
 await expect(page.getByRole('alertdialog')).toHaveCount(0);
 await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();
 await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
 await expect(page.getByLabel('Peak profile',{exact:true})).toHaveValue('voigt');
});

for(const profile of ['voigt','split-voigt','fcj-voigt'] as const)for(const scenario of [{language:'en',theme:'light',density:'standard',width:1440},{language:'ru',theme:'dark',density:'compact',width:760}] as const){
 test(`${profile} ${scenario.language} ${scenario.theme} ${scenario.density} controls fit the panel`,async({page},info)=>{
  await page.addInitScript(settings=>localStorage.setItem('apio.settings',JSON.stringify(settings)),scenario);
  await page.setViewportSize({width:scenario.width,height:800});await page.goto('/');
  const {project}=xrdFixture();project.viewport={xMin:9.5,xMax:18.5,yMin:45,yMax:55};await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
  await installXrdBridge(page);const ru=scenario.language==='ru';
  await page.locator('.app-header').getByRole('button',{name:ru?'Математика':'Mathematics',exact:true}).click();await page.getByLabel(ru?'Операция':'Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel');await panel.getByLabel(ru?'Профиль пиков':'Peak profile',{exact:true}).selectOption(profile);
  expect(await panel.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);
  await expect(panel.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();
  await panel.getByLabel(ru?'Профиль пиков':'Peak profile',{exact:true}).focus();
  if(profile==='fcj-voigt')await panel.getByLabel(ru?'Радиус образец–детектор L, мм':'Sample–detector radius L, mm',{exact:true}).focus();
  await page.screenshot({path:info.outputPath(`${profile}-${scenario.language}-${scenario.theme}.png`)});
 });
}
