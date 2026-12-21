import {test,expect,type Page} from '@playwright/test';
import {readWorkspace,workspaceKind} from '../../src/features/workspace/archive';
import {spawn,type ChildProcess} from 'node:child_process';
import {calibrationFixture} from '../fixtures/xrdCalibration';
import {xrdFixture,syntheticCif} from '../fixtures/xrd';
import {applyCalibration} from '../../src/features/analysis/xrd/calibration/operations';
import {applyXrdFit} from '../../src/features/analysis/xrd/operations';
import {calibrationScopeOf} from '../../src/features/analysis/xrd/calibration/link';
import {installXrdBridge} from '../fixtures/xrdBridge';
import type {ProjectDocument} from '../../src/domain/model';

async function prepare(page:Page,language='en'){
 await page.goto('/');const f=calibrationFixture();f.project.viewport={xMin:10,xMax:145,yMin:0,yMax:.2};
 await page.locator('input[type=file]').setInputFiles({name:'Gaussian widths.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(f.project))});await installXrdBridge(page);
 await page.evaluate(record=>{
  const internals=Reflect.get(window,'__TAURI_INTERNALS__'),original=internals.invoke,state=Reflect.get(window,'xrdTest');
  internals.invoke=async(command:string,args:{request:{action:string;request:unknown}},options?:unknown)=>{
   if(command==='xrd_start'&&args.request.action==='calibrate-widths'){
    state.requests.push(structuredClone(args.request));const q=JSON.parse(JSON.stringify(args.request.request),(key,value)=>['angle','value','sigma','wavelength','tolerance'].includes(key)&&value!==null?Number(value):value);q.reference=q.reference.map(Number);state.result={...record,request:q};return;
   }return original(command,args,options);
  };
 },f.result);
 const en=language==='en';await page.locator('.app-header').getByRole('button',{name:en?'Mathematics':'Математика',exact:true}).click();await page.getByLabel(en?'Operation':'Операция',{exact:true}).selectOption('xrd-calibration');
 return{...f,p:page.locator('.xrd-calibration-panel'),en};
}
async function fill(page:Page,language='en'){
 const f=await prepare(page,language),{p,en}=f,q=f.parameters;
 await p.getByRole('radio',{name:'FWHM²',exact:true}).click();
 for(const [ru,english,value] of [['Эталон','Standard',q.standard],['Источник и обоснование','Reference and justification',q.reference_source],['Прибор','Instrument',q.instrument],['Условия съёмки','Acquisition conditions',q.conditions]])await p.getByLabel(en?english:ru,{exact:true}).fill(value);
 await p.getByLabel(en?'Reference specimen contribution':'Вклад образца-эталона',{exact:true}).selectOption('specified');
 for(const [i,key] of ['U','V','W'].entries())await p.getByLabel(`${key} ref, °²`,{exact:true}).fill(String(q.reference[i]));
 await p.getByLabel(en?'Use source σY':'Использовать σY источника',{exact:true}).check();
 await p.getByLabel(en?'I confirm X = 2θ and Y = Gaussian width':'Подтверждаю X = 2θ и Y = гауссова ширина',{exact:true}).check();
 const details=p.locator('.calibration-holdouts');if(!(await details.getAttribute('open')))await details.locator('summary').click();
 for(const [i,o] of f.result.request.observations.entries())await p.getByLabel(`${en?'Hold out row':'Контрольная строка'} ${i+1}`,{exact:true}).setChecked(q.holdout_ids.includes(o.id));
 return f;
}
async function saved(page:Page){await page.evaluate(()=>Reflect.get(window,'xrdTest').saved=[]);await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);const bytes=Uint8Array.from(await page.evaluate(()=>Reflect.get(window,'xrdTest').saved as number[]));if(workspaceKind(bytes)){const archive=await readWorkspace(bytes);return archive.graph(archive.manifest.activeId!)}return JSON.parse(new TextDecoder().decode(bytes)) as ProjectDocument}
test.beforeEach(async({page})=>page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'}))));

test('width calibration is explicit, saved, undoable and cancelled when its recipe changes',async({page})=>{
 const f=await fill(page),p=f.p;await p.getByRole('button',{name:'Fit Gaussian widths',exact:true}).click();await expect(p.locator('.calibration-report')).toContainText('Held-out width check passed');
 await p.getByRole('button',{name:'Add result',exact:true}).click();const next=await saved(page);expect(next.schemaVersion).toBe('1.8.0');expect(next.datasets[0].points).toEqual(f.project.datasets[0].points);expect(next.calculations[0].data?.xrdCalibration?.coefficients).toEqual(f.result.coefficients);
 await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect((await saved(page)).calculations).toHaveLength(0);await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect((await saved(page)).calculations[0].kind).toBe('xrd-calibration');
 await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=true);await p.getByRole('button',{name:'Fit Gaussian widths',exact:true}).click();await p.getByLabel('Acquisition conditions',{exact:true}).fill('changed conditions');await page.evaluate(()=>Reflect.get(window,'xrdTest').gate=false);await expect(p.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);
 await page.locator('input[type=file]').first().setInputFiles({name:'Reopened.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(next))});expect((await saved(page)).calculations[0].data?.xrdCalibration).toEqual(next.calculations[0].data?.xrdCalibration);
});

test('real Rust calibration runs through the client/decoder and survives APH reopening',async({page})=>{
 const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Set APIO_XRD_WORKER_EXE to the built numerical or desktop executable');const children=new Map<string,ChildProcess>();
 await page.exposeFunction('calibrationWorker',(id:string,request:unknown)=>new Promise<string>((resolve,reject)=>{const child=spawn(exe!,['--apio-xrd-worker'],{windowsHide:true,stdio:'pipe'});children.set(id,child);const output:Buffer[]=[],errors:Buffer[]=[];child.stdout.on('data',d=>output.push(d));child.stderr.on('data',d=>errors.push(d));child.on('error',reject);child.on('close',code=>{children.delete(id);const line=Buffer.concat(output).toString('utf8').split(/\r?\n/).find(s=>s.startsWith('R'));if(code!==0||!line)reject(new Error(Buffer.concat(errors).toString('utf8')));else resolve(line.slice(1))});child.stdin.end(JSON.stringify(request))}));
 try{
  const {p}=await fill(page);await page.evaluate(()=>{const api=Reflect.get(window,'__TAURI_INTERNALS__'),original=api.invoke,state=Reflect.get(window,'xrdTest'),jobs=new Map<string,{status:string;stage:string;error:string|null;result?:string}>();api.invoke=async(command:string,args:{requestId:string;request:unknown},options?:unknown)=>{const id=args?.requestId;if(command==='xrd_start'){state.requests.push(args.request);const job={status:'running',stage:'calibration',error:null} as {status:string;stage:string;error:string|null;result?:string};jobs.set(id,job);void Reflect.get(window,'calibrationWorker')(id,args.request).then((result:string)=>{job.result=result;job.status='done'},(e:Error)=>{job.status='error';job.error=String(e)});return}if(command==='xrd_poll')return jobs.get(id);if(command==='xrd_result')return new TextEncoder().encode(jobs.get(id)!.result).buffer;if(command==='xrd_cancel'){jobs.delete(id);return}return original(command,args,options)}});
  await p.getByRole('button',{name:'Fit Gaussian widths',exact:true}).click();await expect(p.locator('.calibration-report')).toContainText('Held-out width check passed');await p.getByRole('button',{name:'Add result',exact:true}).click();const next=await saved(page);expect(next.calculations[0].data?.xrdCalibration?.engine_version).toBe('apio-xrd-calibration-1');await page.locator('input[type=file]').first().setInputFiles({name:'Real calibration.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(next))});expect((await saved(page)).calculations[0].data?.xrdCalibration).toEqual(next.calculations[0].data?.xrdCalibration);
 }finally{for(const child of children.values())child.kill()}
});

test('a saved calibration can drive a fit and remains inspectable from Data and results',async({page})=>{
 const f=await prepare(page),raw=xrdFixture(),cal=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Calibration');
 raw.project.datasets[0].points=raw.project.datasets[0].points.map((p,i)=>({...p,x:20+100*i/79}));
 const project={...cal,datasets:[...cal.datasets,...raw.project.datasets],series:[...cal.series,...raw.project.series]};
 await page.locator('input[type=file]').first().setInputFiles({name:'Linked.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
 const p=page.locator('.xrd-panel');await p.getByLabel('Source series',{exact:true}).selectOption(`dataset:${raw.project.datasets[0].id}`);await p.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Reference.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
 await p.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await p.getByLabel('From 2θ, °',{exact:true}).fill('20');await p.getByLabel('To 2θ, °',{exact:true}).fill('120');await p.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
 await p.getByLabel('Instrument profile source',{exact:true}).selectOption(cal.calculations[0].id);const run=p.getByRole('button',{name:'Refine profile',exact:true});await expect(run).toBeDisabled();await p.getByLabel('I confirm the same instrument, geometry and acquisition conditions',{exact:true}).check();await expect(run).toBeEnabled();await expect(p).toContainText('Sizes remain apparent');
 await run.click();await p.getByRole('button',{name:'Add result',exact:true}).click();const next=await saved(page),master=next.calculations.find(c=>c.kind==='xrd-fit')!;expect(master.sourceDatasetIds).toEqual([raw.project.datasets[0].id,cal.calculations[0].resultDatasetId]);expect(master.parameters.settings).toMatchObject({instrument:f.result.coefficients});
 await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();await page.getByRole('treeitem',{name:/Calibration/}).first().click();await expect(page.locator('.result-details .calibration-report')).toContainText('Held-out width check passed');
});

test('changed acquisition conditions visibly require one fresh confirmation in the fit editor',async({page})=>{
 const f=await prepare(page),raw=xrdFixture(),cal=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Calibration');raw.project.datasets[0].points=raw.project.datasets[0].points.map((p,i)=>({...p,x:20+100*i/79}));raw.result.x=raw.project.datasets[0].points.map(p=>p.x);
 const p={...cal,datasets:[...cal.datasets,...raw.project.datasets],series:[...cal.series,...raw.project.series]},params={...raw.parameters,calibrationId:cal.calculations[0].id,calibrationConditionsConfirmed:true,calibrationScope:calibrationScopeOf(f.result.request),settings:{...raw.parameters.settings,min_angle:20,max_angle:120}},linked=applyXrdFit(p,raw.project.series[0].id,params,raw.result,'Linked refinement');
 const r=structuredClone(f.result);r.request.instrument='Changed instrument';r.request.conditions='Changed optics';const next=applyCalibration(linked,linked.series[0].id,{...f.parameters,instrument:r.request.instrument,conditions:r.request.conditions},r,'Calibration',cal.calculations[0].id);
 await page.locator('input[type=file]').first().setInputFiles({name:'Reconfirm.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(next))});await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();await page.getByRole('treeitem',{name:/Linked refinement/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
 const panel=page.locator('.xrd-panel'),check=panel.getByLabel('I confirm the same instrument, geometry and acquisition conditions',{exact:true}),run=panel.getByRole('button',{name:'Refine profile',exact:true});await expect(check).not.toBeChecked();await expect(run).toBeDisabled();await check.check();await expect(run).toBeEnabled();await run.click();await panel.getByRole('button',{name:'Apply',exact:true}).click();const savedProject=await saved(page);expect(savedProject.calculations.find(c=>c.kind==='xrd-fit')!.parameters.calibrationScope).toMatchObject({instrument:'Changed instrument',conditions:'Changed optics'});
});

test('FCJ keeps an incompatible calibration link visible and clears its coefficients on explicit manual detach',async({page})=>{
 const f=await prepare(page),raw=xrdFixture(),cal=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Calibration');
 const project={...cal,datasets:[...cal.datasets,...raw.project.datasets],series:[...cal.series,...raw.project.series]};
 await page.locator('input[type=file]').first().setInputFiles({name:'FCJ calibration guard.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(project))});
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
 const p=page.locator('.xrd-panel'),source=p.getByLabel('Instrument profile source',{exact:true});
 await source.selectOption(cal.calculations[0].id);await p.getByLabel('Peak profile',{exact:true}).selectOption('fcj-voigt');
 await expect(source).toHaveValue(cal.calculations[0].id);await expect(p).toContainText('Linked width calibration does not separate axial broadening');
 await source.selectOption('');await p.getByText('Refinement settings',{exact:true}).click();
 await expect(p.getByLabel('Enter a Caglioti instrument function',{exact:true})).not.toBeChecked();await expect(p.getByLabel('W',{exact:true})).toHaveCount(0);
 await expect(p.getByRole('button',{name:'Refine profile',exact:true})).toBeDisabled();
});

for(const language of ['ru','en'])for(const theme of ['light','dark'])for(const density of ['compact','standard'])test(`${language} ${theme} ${density} calibration fits narrow and wide layouts`,async({page},info)=>{
 await page.addInitScript(options=>localStorage.setItem('apio.settings',JSON.stringify(options)),{language,theme,density});const {p,en}=await fill(page,language);await p.getByRole('button',{name:en?'Fit Gaussian widths':'Аппроксимировать ширины',exact:true}).click();await expect(p.locator('.calibration-report')).toBeVisible();
 for(const width of [1440,1024]){await page.setViewportSize({width,height:800});await p.locator('.calibration-report').scrollIntoViewIfNeeded();expect(await p.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);await page.screenshot({path:info.outputPath(`calibration-${language}-${theme}-${density}-${width}.png`)});await p.locator('.panel-body').evaluate(e=>e.scrollTop=0);await page.screenshot({path:info.outputPath(`calibration-settings-${language}-${theme}-${density}-${width}.png`)});}
});

for(const linked of [false,true])test(`saved apparent size remains qualified after APH reopen (linked=${linked})`,async({page})=>{
 const raw=xrdFixture(),f=calibrationFixture();
 const cal=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Width standard');
 raw.project.datasets[0].points=raw.project.datasets[0].points.map((p,i)=>({...p,x:20+100*i/79}));
 raw.result.x=raw.project.datasets[0].points.map(p=>p.x);
 const project={...cal,datasets:[...cal.datasets,...raw.project.datasets],series:[...cal.series,...raw.project.series]};
 const params={...raw.parameters,settings:{...raw.parameters.settings,min_angle:20,max_angle:120},...(linked?{calibrationId:cal.calculations[0].id,calibrationConditionsConfirmed:true,calibrationScope:calibrationScopeOf(f.result.request)}:{})};
 const original=applyXrdFit(project,raw.project.series[0].id,params,raw.result,'Apparent size witness');
 const open=async(name:string,record:ProjectDocument)=>page.locator('input[type=file]').first().setInputFiles({name,mimeType:'application/json',buffer:Buffer.from(JSON.stringify(record))});
 await page.goto('/');
 await open('Size witness.aph',original);
 await installXrdBridge(page);
 const next=await saved(page),master=next.calculations.find(c=>c.kind==='xrd-fit')!;
 expect(master.status).toBe('valid');
 expect(master.data?.xrd?.phases[0].size_a).toBe(80);
 expect(master.sourceDatasetIds).toEqual(linked?[raw.project.datasets[0].id,cal.calculations[0].resultDatasetId]:[raw.project.datasets[0].id]);
 expect(next.datasets.find(d=>d.id===raw.project.datasets[0].id)).toEqual(raw.project.datasets[0]);
 await open('Reopened size witness.aph',next);
 await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();
 await page.getByRole('button',{name:'Data and results',exact:true}).click();
 await page.getByRole('treeitem',{name:/Apparent size witness/}).first().click();
 const report=page.locator('.result-details .xrd-report');
 await expect(report.locator('dt').filter({hasText:'Apparent D'})).toHaveCount(1);
 await expect(report).toContainText('microstrain is not estimated separately');
});
