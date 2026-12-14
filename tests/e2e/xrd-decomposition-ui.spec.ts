import {test,expect,type Page} from '@playwright/test';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {analysisRunLabel} from './helpers';
import type {XrdRequest} from '../../src/features/analysis/xrd/types';

/** Transport-only fixture. The real worker tests validate the numerical methods. */
async function installDecompositionUiBridge(page:Page){
 await installXrdBridge(page);
 await page.evaluate(()=>{
  const bridge=Reflect.get(window,'__TAURI_INTERNALS__'),original=bridge.invoke,state=Reflect.get(window,'xrdTest');
  bridge.invoke=async(command:string,args:{request:XrdRequest},options?:unknown)=>{
   if(command!=='xrd_start'||args.request.action!=='fit'||!args.request.request.settings.decomposition)return original(command,args,options);
   const q=args.request.request,d=q.settings.decomposition!,min=Number(q.settings.min_angle),max=Number(q.settings.max_angle),points=q.x.map((x,i)=>({x:Number(x),y:Number(q.y[i])})).filter(p=>p.x>=min&&p.x<=max),phase=q.phases[0];
   const ranges=q.settings.excluded_ranges?.map(([a,b])=>[Number(a),Number(b)] as [number,number])??[],excluded=(x:number)=>ranges.some(([a,b])=>x>=a&&x<=b),excluded_count=points.filter(p=>excluded(p.x)).length;
   state.requests.push(structuredClone(args.request));
   state.result={engine_version:d.method==='pawley'?'apio-xrd-7':'apio-xrd-8',x:points.map(p=>p.x),observed:points.map(p=>p.y),calculated:points.map(p=>p.y-.1),background:points.map(()=>45),residual:points.map(()=>.1),weights:points.map(p=>excluded(p.x)?0:1/Math.max(p.y,1)),contributions:[{phase_id:phase.id,name:phase.name,values:points.map(p=>p.y-45.1)}],phases:[],rwp_pct:.2,zero_shift_deg:0,composition_sensitive:false,background_diagnostics:null,elapsed_ms:1,wpd:null,notes:['Synthetic UI transport fixture.'],...(ranges.length?{exclusions:{ranges,included_count:points.length-excluded_count,excluded_count}}:{}),decomposition:{method:d.method,intensity_constraint:'nonnegative',stop:'converged',iterations:5,evaluations:6,phases:q.phases.map(p=>({id:p.id,name:p.name,space_group:'P m -3 m',cell:{a:5,b:5,c:5,alpha:90,beta:90,gamma:90},diagnostics:[]})),groups:[{id:phase.id+'/1',phase_id:phase.id,hkls:[[1,0,0]],two_theta_deg:17.72,integrated_intensity:12,sigma:null,inseparable:false}],intensity_rank:1,intensity_condition:1,correlations:[],gaussian_fwhm_deg:Number(d.gaussian_fwhm_deg),lorentzian_fwhm_deg:Number(d.lorentzian_fwhm_deg),notes:['Fixed independent background.']}};
   return null;
  };
 });
}

test('switches to independent decomposition controls and restores structural parameters',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await installXrdBridge(page);await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
 await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');const p=page.locator('.xrd-panel');
 await expect(p.getByLabel('Analysis method',{exact:true})).toBeVisible({timeout:1500});
 await p.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
 await p.getByText('Refinement settings',{exact:true}).click();await p.getByLabel('Layered broadening and [001] texture',{exact:true}).check();await p.getByLabel('Enter a Caglioti instrument function',{exact:true}).check();await p.getByLabel('W',{exact:true}).fill('.04');
 await p.getByLabel('Also run WPD',{exact:true}).check();
 await p.getByLabel('Analysis method',{exact:true}).selectOption('pawley');
 await expect(p.getByLabel('Gaussian FWHM G, °',{exact:true})).toHaveValue('0.15');
 await expect(p.getByLabel('Lorentzian FWHM L, °',{exact:true})).toHaveValue('0.1');
 for(const label of ['Peak profile','Control individual parameters','Also run WPD','Layered broadening and [001] texture'])await expect(p.getByLabel(label,{exact:true})).toHaveCount(0);
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeEnabled();
 await p.getByLabel('Gaussian FWHM G, °',{exact:true}).fill('0');await p.getByLabel('Lorentzian FWHM L, °',{exact:true}).fill('0');
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();await expect(p).toContainText('Enter finite nonnegative G and L');
 await p.getByLabel('Lorentzian FWHM L, °',{exact:true}).fill('.1');
 await p.getByLabel('Refine unit cell',{exact:true}).check();await p.getByLabel('Gaussian FWHM G, °',{exact:true}).fill('.2');
 await p.getByLabel('Analysis method',{exact:true}).selectOption('le-bail');await expect(p.getByLabel('Gaussian FWHM G, °',{exact:true})).toHaveValue('0.2');
 await p.getByLabel('Analysis method',{exact:true}).selectOption('structural');
 await expect(p.getByLabel('Layered broadening and [001] texture',{exact:true})).toBeChecked();await expect(p.getByLabel('Also run WPD',{exact:true})).toBeChecked();await expect(p.getByLabel('W',{exact:true})).toHaveValue('0.04');
});

for(const language of ['en','ru'] as const)test(`compact ${language} decomposition controls fit a narrow panel and accept masks without a structural recipe`,async({page},info)=>{
 const ru=language==='ru';await page.addInitScript(language=>localStorage.setItem('apio.settings',JSON.stringify({language,theme:'dark',density:'compact'})),language);
 await page.setViewportSize({width:760,height:800});await page.goto('/');const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});await installXrdBridge(page);
 await page.locator('.app-header').getByRole('button',{name:ru?'Математика':'Mathematics',exact:true}).click();await page.getByLabel(ru?'Операция':'Operation',{exact:true}).selectOption('xrd-fit');const p=page.locator('.xrd-panel');
 await p.getByLabel(ru?'Добавить CIF…':'Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await p.getByLabel(ru?'Длина волны λ₁, Å':'Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel(ru?'Подтверждаю назначение 2θ / интенсивность':'Confirm 2θ / intensity assignment',{exact:true}).check();
 await p.getByLabel(ru?'Метод анализа':'Analysis method',{exact:true}).selectOption('le-bail');
 await p.getByText(ru?'Исключаемые диапазоны':'Excluded intervals',{exact:true}).click();await p.getByLabel(ru?'От, °':'From, °',{exact:true}).fill('13');await p.getByLabel(ru?'До, °':'To, °',{exact:true}).fill('13.2');await p.getByRole('button',{name:ru?'Исключить интервал':'Exclude interval',exact:true}).click();
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeEnabled();expect(await p.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);
 await p.getByLabel('Gaussian FWHM G, °',{exact:true}).focus();await page.screenshot({path:info.outputPath(`decomposition-${language}-compact.png`)});
});

for(const method of ['pawley','le-bail'] as const)test(`${method} preview, apply and edit show the dedicated report and method settings`,async({page},info)=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));await page.goto('/');const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});await installDecompositionUiBridge(page);
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');const p=page.locator('.xrd-panel');
 await p.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
 await p.getByLabel('Analysis method',{exact:true}).selectOption(method);await p.getByLabel('Gaussian FWHM G, °',{exact:true}).fill('.25');await p.getByLabel('Refine zero shift',{exact:true}).check();await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();
 const report=p.locator('.xrd-decomposition-report');await expect(report).toBeVisible();await expect(report).toContainText(method==='pawley'?'Pawley':'Le Bail');await expect(report).toContainText('Converged');await expect(report).not.toContainText('Model fraction');await expect(report).not.toContainText('D, Å');
 const groups=report.locator('details').filter({has:page.getByText('Reflection-group intensities (1)',{exact:true})});
 await expect(groups).not.toHaveAttribute('open','');
 await expect(groups.getByRole('table')).toBeHidden();
 await expect(report.getByText('Does not determine phase fractions or crystallite size.',{exact:true})).toBeVisible();
 await groups.locator(':scope > summary').click();
 await expect(groups.getByRole('table')).toBeVisible();
 await expect(groups.getByRole('cell',{name:'17.72',exact:true})).toBeVisible();
 await groups.locator(':scope > summary').click();
 await expect(report.getByText('Does not determine phase fractions or crystallite size.',{exact:true})).toHaveCSS('font-size','14px');
 await report.scrollIntoViewIfNeeded();await report.screenshot({path:info.outputPath(`${method}-report.png`)});
 await p.getByRole('button',{name:'Add result',exact:true}).click();await expect(p.locator('.xrd-decomposition-report')).toHaveCount(0);
 await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();
 await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
 await expect(p.getByLabel('Analysis method',{exact:true})).toHaveValue(method);await expect(p.getByLabel('Gaussian FWHM G, °',{exact:true})).toHaveValue('0.25');await expect(p.getByLabel('Refine zero shift',{exact:true})).toBeChecked();await expect(p.locator('.xrd-decomposition-report')).toContainText('Converged');
});

test('manual decomposition supports require separate review and independence confirmation',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));await page.goto('/');const {project}=xrdFixture();
 await page.locator('input[type=file]').setInputFiles({name:'Synthetic.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});await installDecompositionUiBridge(page);
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');const p=page.locator('.xrd-panel');
 await p.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();await p.getByLabel('Analysis method',{exact:true}).selectOption('pawley');
 await p.getByText('Background',{exact:true}).click();await p.getByLabel('Automatic supports',{exact:true}).uncheck();
 await expect(p.getByLabel('Supports chosen independently of fitted profile',{exact:true})).not.toBeChecked();await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();
 await p.getByLabel('Supports: 2θ, level, tolerance — one per line',{exact:true}).fill('10 45 1\n12 45 1\n16 45 1\n17.9 45 1');await p.getByLabel('Supports reviewed',{exact:true}).check();
 await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();await p.getByLabel('Supports chosen independently of fitted profile',{exact:true}).check();await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeEnabled();
 const supports=p.getByRole('textbox',{name:/^Supports:/});await supports.fill('10 46 1\n12 45 1\n16 45 1\n17.9 45 1');
 await expect(p.getByLabel('Supports reviewed',{exact:true})).not.toBeChecked();await expect(p.getByLabel('Supports chosen independently of fitted profile',{exact:true})).not.toBeChecked();await expect(p.getByRole('button',{name:analysisRunLabel,exact:true})).toBeDisabled();
 await p.getByLabel('Supports reviewed',{exact:true}).check();await p.getByLabel('Supports chosen independently of fitted profile',{exact:true}).check();
 await p.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(p.locator('.xrd-decomposition-report')).toBeVisible();await p.getByRole('button',{name:'Add result',exact:true}).click();
});
