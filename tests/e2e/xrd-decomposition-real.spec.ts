import {test,expect,type Page} from '@playwright/test';
import {spawn,type ChildProcess} from 'node:child_process';
import {writeFile} from 'node:fs/promises';
import reference from '../fixtures/decomposition-reference.json' with {type:'json'};
import {xrdFixture} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {id,type ProjectDocument} from '../../src/domain/model';
import {serialize} from '../../src/domain/project';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {analysisRunLabel} from './helpers';
async function realBridge(page:Page,exe:string,children:Map<string,ChildProcess>){
 await page.exposeFunction('runRealXrd',(requestId:string,request:unknown)=>new Promise<string>((resolve,reject)=>{
  const child=spawn(exe,['--apio-xrd-worker'],{windowsHide:true,stdio:'pipe'});children.set(requestId,child);const output:Buffer[]=[],error:Buffer[]=[];
  child.stdout.on('data',data=>output.push(data));child.stderr.on('data',data=>error.push(data));child.on('error',reject);child.stdin.on('error',reject);
  child.on('close',code=>{children.delete(requestId);const wire=Buffer.concat(output).toString('utf8');const frame=wire.split(/\r?\n/).find(line=>line.startsWith('R'));if(code!==0||!frame){const details=wire.split(/\r?\n/).find(line=>line.startsWith('E'));reject(new Error(details?.slice(1)||Buffer.concat(error).toString('utf8')||wire||'Missing XRD result frame'));}else resolve(frame.slice(1))});child.stdin.end(JSON.stringify(request));
 }));
 await page.exposeFunction('cancelRealXrd',(id:string)=>{children.get(id)?.kill()});
 await installXrdBridge(page);await page.evaluate(()=>{
  const state=Reflect.get(window,'xrdTest'),internals=Reflect.get(window,'__TAURI_INTERNALS__'),original=internals.invoke;
  const jobs=new Map<string,{status:string;stage:string;error:string|null;result?:string}>();
  internals.invoke=async(command:string,args:{requestId:string;request:unknown},options?:unknown)=>{
   const id=args?.requestId;
   if(command==='xrd_start'){state.requests.push(args.request);const job={status:'running',stage:'fit',error:null} as {status:string;stage:string;error:string|null;result?:string};jobs.set(id,job);void Reflect.get(window,'runRealXrd')(id,args.request).then((result:string)=>{state.realRaw=result;job.result=result;job.status='done'},(error:Error)=>{job.error=error.message;job.status='error'});return}
   if(command==='xrd_poll')return jobs.get(id);if(command==='xrd_result')return new TextEncoder().encode(jobs.get(id)!.result).buffer;
   if(command==='xrd_cancel'){await Reflect.get(window,'cancelRealXrd')(id);jobs.delete(id);return}return original(command,args,options);
  };
 });
}
for(const method of ['pawley','le-bail'] as const)test(`real Rust ${method}: independent intensities, save/reopen/edit and Undo`,async({page},info)=>{
 test.setTimeout(90000);const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Build native core and set APIO_XRD_WORKER_EXE');const children=new Map<string,ChildProcess>();
 try{
  await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));await page.goto('/');
  const {project}=xrdFixture();project.datasets[0].points=reference.x.map((x,i)=>({x,y:reference.y[i],id:id(),errorY:2}));project.viewport={xMin:10,xMax:60,yMin:0,yMax:1000};
  await page.locator('input[type=file]').setInputFiles({name:'IndependentVoigt.aph',mimeType:'application/json',buffer:Buffer.from(serialize(project))});await realBridge(page,exe!,children);
  await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel');await panel.getByLabel('Analysis method',{exact:true}).selectOption(method);await panel.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(reference.cif)});
  await panel.getByLabel('Wavelength λ₁, Å',{exact:true}).fill(String(reference.wavelength));await panel.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
  await panel.getByLabel('From 2θ, °',{exact:true}).fill('10');await panel.getByLabel('To 2θ, °',{exact:true}).fill('60');
  await panel.getByText('Background',{exact:true}).click();await panel.getByLabel('Automatic supports',{exact:true}).uncheck();await panel.getByLabel('Supports: 2θ, level, tolerance — one per line',{exact:true}).fill([10,20,30,40,50,60].map(x=>`${x} 50 .0000001`).join('\n'));
  await panel.getByLabel('Supports reviewed',{exact:true}).check();await panel.getByLabel('Supports chosen independently of fitted profile',{exact:true}).check();
  await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(panel.getByRole('button',{name:'Add result',exact:true})).toBeVisible({timeout:60000});
  await expect(panel.locator('.xrd-decomposition-report')).toBeVisible();await page.screenshot({path:info.outputPath(`${method}-real.png`)});
  await panel.getByRole('button',{name:'Add result',exact:true}).click();
  const save=async()=>{await page.evaluate(()=>{Reflect.get(window,'xrdTest').saved=[]});await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);return page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument)};
  const saved=await save(),data=saved.calculations[0].data!.xrd!;expect(saved.schemaVersion).toBe('1.12.0');expect(data.engine_version).toBe(method==='pawley'?'apio-xrd-7':'apio-xrd-8');expect(data.phases).toEqual([]);expect(data.decomposition!.groups).toHaveLength(reference.areas.length);expect(data.rwp_pct).toBeLessThan(.001);expect(data.decomposition!.intensity_rank).toBe(reference.areas.length);
  // Centers outside the measured window contribute tails, but their areas are weakly determined.
  for(const [i,center] of reference.centers.entries()){const group=data.decomposition!.groups.find(g=>Math.abs(g.two_theta_deg-center)<1e-8)!;expect(group).toBeDefined();if(center<=60)expect(Math.abs(group.integrated_intensity-reference.areas[i])/reference.areas[i]).toBeLessThan(.0001);else expect(group.integrated_intensity).toBeGreaterThanOrEqual(0);}
  expect(saved.datasets[0].points).toEqual(project.datasets[0].points);
  await page.locator('input[type=file]').first().setInputFiles({name:`${method}.aph`,mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
  const editor=page.locator('.xrd-panel');await expect(editor.getByLabel('Analysis method',{exact:true})).toHaveValue(method);await expect(editor.getByLabel('Supports chosen independently of fitted profile',{exact:true})).toBeChecked();
  await editor.getByLabel('Gaussian FWHM G, °',{exact:true}).fill('.16');await editor.getByRole('button',{name:analysisRunLabel,exact:true}).click();await editor.getByRole('button',{name:'Apply',exact:true}).click();const updated=await save();expect((updated.calculations[0].parameters.settings as {decomposition:{gaussian_fwhm_deg:number}}).decomposition.gaussian_fwhm_deg).toBe(.16);expect(updated.datasets.map(d=>d.id)).toEqual(saved.datasets.map(d=>d.id));
  await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect(((await save()).calculations[0].parameters.settings as {decomposition:{gaussian_fwhm_deg:number}}).decomposition.gaussian_fwhm_deg).toBe(.15);
  await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect(((await save()).calculations[0].parameters.settings as {decomposition:{gaussian_fwhm_deg:number}}).decomposition.gaussian_fwhm_deg).toBe(.16);
 }finally{for(const child of children.values())child.kill()}
});


test('real Rust Pawley fits five ordered discrete lines and saves a 1.13 recipe',async({page},info)=>{
 test.setTimeout(90000);const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Build native core and set APIO_XRD_WORKER_EXE');const children=new Map<string,ChildProcess>();
 const lines=[1.6,1.55,1.5,1.45,1.4].map((wavelength_a,i)=>({wavelength_a,relative_intensity:i+1}));
 const sigma=.18/(2*Math.sqrt(2*Math.log(2))),angle=(w:number)=>360/Math.PI*Math.asin(w/2),gauss=(x:number)=>Math.exp(-.5*(x/sigma)**2)/(sigma*Math.sqrt(2*Math.PI));
 const {project}=xrdFixture();project.datasets[0].points=Array.from({length:601},(_,i)=>{const x=80+i*.05;return {id:id(),x,y:50+120*lines.reduce((sum,line)=>sum+line.relative_intensity/15*gauss(x-angle(line.wavelength_a)),0),errorY:2}});project.viewport={xMin:80,xMax:110,yMin:0,yMax:600};
 const cif=reference.cif.replace(/(_cell_length_[abc]\s+)5(?:\.0+)?/g,(_match,label:string)=>`${label}1`);
 expect(cif).not.toBe(reference.cif);
 try{
  await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));await page.goto('/');
  await page.locator('input[type=file]').setInputFiles({name:'IndependentSpectrum.aph',mimeType:'application/json',buffer:Buffer.from(serialize(project))});await realBridge(page,exe!,children);
  await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel');await panel.getByLabel('Analysis method',{exact:true}).selectOption('pawley');
  await panel.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Cubic.cif',mimeType:'text/plain',buffer:Buffer.from(cif)});
  await panel.getByLabel('Use an explicit radiation line list',{exact:true}).check();
  for(const [i,line] of lines.entries()){
   if(i>0)await panel.getByRole('button',{name:'Add line',exact:true}).click();
   await panel.getByLabel(`Wavelength ${i+1}, Å`,{exact:true}).fill(String(line.wavelength_a));
   await panel.getByLabel(`Relative intensity ${i+1}`,{exact:true}).fill(String(line.relative_intensity));
  }
  await panel.getByLabel('Gaussian FWHM G, °',{exact:true}).fill('.18');await panel.getByLabel('Lorentzian FWHM L, °',{exact:true}).fill('0');
  await panel.getByLabel('From 2θ, °',{exact:true}).fill('80');await panel.getByLabel('To 2θ, °',{exact:true}).fill('110');
  await panel.getByText('Background',{exact:true}).click();await panel.getByLabel('Automatic supports',{exact:true}).uncheck();await panel.getByRole('textbox',{name:/^Supports:/}).fill([80,90,100,110].map(x=>`${x} 50 .0000001`).join('\n'));
  await panel.getByLabel('Supports reviewed',{exact:true}).check();await panel.getByLabel('Supports chosen independently of fitted profile',{exact:true}).check();await panel.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
  await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();await expect(panel.getByRole('button',{name:'Add result',exact:true})).toBeVisible({timeout:60000});
  await expect(panel.locator('.xrd-decomposition-report')).toBeVisible();await page.screenshot({path:info.outputPath('five-line-pawley.png')});
  await panel.getByRole('button',{name:'Add result',exact:true}).click();await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
  await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
  const saved=await page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);
  const calc=saved.calculations[0],xrd=calc.data!.xrd!;
  expect(saved.schemaVersion).toBe('1.13.0');expect((calc.parameters.settings as {radiation_lines?:unknown}).radiation_lines).toEqual(lines);
  expect(xrd.decomposition!.groups).toHaveLength(1);expect(xrd.decomposition!.groups[0].integrated_intensity).toBeCloseTo(120,4);
  expect(xrd.decomposition!.groups[0].two_theta_deg).toBeCloseTo(angle(lines[0].wavelength_a),6);expect(xrd.rwp_pct).toBeLessThan(.001);
  expect(saved.datasets[0].points).toEqual(project.datasets[0].points);
  await page.locator('input[type=file]').first().setInputFiles({name:'FiveLinesSaved.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
  await expect(panel.getByLabel('Wavelength 5, Å',{exact:true})).toHaveValue('1.4');
 }finally{for(const child of children.values())child.kill()}
});
test('reports the full dense solver budget without starting a fit or applying a partial result', async ({page}) => {
 test.setTimeout(30000);
 const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Build native core');
 const children=new Map<string,ChildProcess>();
 const {project}=xrdFixture();
 project.datasets[0].points=Array.from({length:101},(_,i)=>({id:id(),x:10+i*.5,y:100+i,errorY:2}));
 const cif=reference.cif.replace(/_cell_length_a 5/,'_cell_length_a 17.12').replace(/_cell_length_b 5/,'_cell_length_b 21.23').replace(/_cell_length_c 5/,'_cell_length_c 23.34').replace(/'P m -3 m'/,"'P 1'").replace(/number 221/,'number 1');
 try {
  await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
  await page.goto('/');
  await page.locator('input[type=file]').setInputFiles({name:'Large.aph',mimeType:'application/json',buffer:Buffer.from(serialize(project))});
  await realBridge(page,exe!,children);
  await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
  await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel');
  await panel.getByLabel('Analysis method',{exact:true}).selectOption('pawley');
  await panel.locator('input[accept=".cif"]').setInputFiles({name:'LargeCell.cif',mimeType:'text/plain',buffer:Buffer.from(cif)});
  await panel.getByRole('spinbutton',{name:/^Wavelength/}).fill('1.5406');
  await panel.getByRole('spinbutton',{name:/^From 2/}).fill('10');
  await panel.getByRole('spinbutton',{name:/^To 2/}).fill('60');
  await panel.getByRole('checkbox',{name:/Confirm 2/}).check();
  await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();
  const error=panel.getByRole('alert');
  await expect(error).toContainText('No reflections were discarded.');
  await expect(error).toContainText(/N=101; G=\d+\/256; N\*G=\d+\/4000000; N\*G\^2=\d+\/120000000/);
  await expect(panel.getByRole('button',{name:'Add result',exact:true})).toHaveCount(0);
 }finally{for(const child of children.values())child.kill()}
});

for(const method of ['pawley','le-bail'] as const)test(`real Rust large fixed ${method} opens the full synthetic scan and reopens its APH recipe`,async({page})=>{
 test.setTimeout(90000);
 const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Build native core');
 const children=new Map<string,ChildProcess>(), {project}=xrdFixture(), a=12.4, width=.18;
 const leBail=method==='le-bail';
 const center=360/Math.PI*Math.asin(1.5406/a), sigma=width/(2*Math.sqrt(2*Math.log(2)));
 project.datasets[0].points=Array.from({length:401},(_,i)=>{const x=10+i/10;return {id:id(),x,y:leBail?10:10+120*Math.exp(-.5*((x-center)/sigma)**2)/(sigma*Math.sqrt(2*Math.PI)),errorY:1}});
 project.viewport={xMin:10,xMax:50,yMin:0,yMax:1000};
 const cif=reference.cif.replace(/_cell_length_a 5/,'_cell_length_a 12.4').replace(/_cell_length_b 5/,'_cell_length_b 13.1').replace(/_cell_length_c 5/,'_cell_length_c 14.2').replace(/'P m -3 m'/,"'P 1'").replace(/number 221/,'number 1');
 try{
  await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
  await page.goto('/');
  await page.locator('input[type=file]').setInputFiles({name:'LargeFixedSynthetic.aph',mimeType:'application/json',buffer:Buffer.from(serialize(project))});
  await realBridge(page,exe!,children);
  await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
  await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel'), optIn=panel.getByRole('checkbox',{name:leBail?/Large Le Bail/:/Large Pawley/});
  await panel.getByLabel('Analysis method',{exact:true}).selectOption(method);
  await expect(optIn).not.toBeChecked();await optIn.check();
  await panel.locator('input[accept=".cif"]').setInputFiles({name:'LargeCell.cif',mimeType:'text/plain',buffer:Buffer.from(cif)});
  await panel.getByRole('spinbutton',{name:/^Wavelength/}).fill('1.5406');
  await panel.getByRole('spinbutton',{name:/^From 2/}).fill('10');
  await panel.getByRole('spinbutton',{name:/^To 2/}).fill('50');
  await panel.getByRole('spinbutton',{name:/^Gaussian FWHM/}).fill('.18');
  await panel.getByRole('spinbutton',{name:/^Lorentzian FWHM/}).fill('0');
  await panel.getByText('Background',{exact:true}).click();
  await panel.getByLabel('Automatic supports',{exact:true}).uncheck();
  await panel.getByRole('textbox',{name:/^Supports:/}).fill([10,20,40,50].map(x=>`${x} 10 .0000001`).join('\n'));
  await panel.getByLabel('Supports reviewed',{exact:true}).check();
  await panel.getByLabel('Supports chosen independently of fitted profile',{exact:true}).check();
  await panel.getByRole('checkbox',{name:/Confirm 2/}).check();
  await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();
  const add=panel.getByRole('button',{name:'Add result',exact:true});
  await expect(add).toBeVisible({timeout:60000});
  await expect(panel.locator('.xrd-decomposition-report')).toContainText(/not evaluated/i);
  if(leBail){
   await panel.locator('.xrd-decomposition-report').getByText(/^Reflection-group intensities /).click();
   await expect(panel.getByRole('columnheader',{name:'Overlap flagged',exact:true})).toBeVisible();
  }
  await add.click();
  const save=async()=>{
   await page.evaluate(()=>{Reflect.get(window,'xrdTest').saved=[]});
   await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
   await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
   return page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);
  };
  const saved=await save();
  expect(saved.schemaVersion).toBe(leBail?'1.15.0':'1.14.0');
  const calc=saved.calculations[0],xrd=calc.data!.xrd!,solver=leBail?'large-fixed-le-bail-v1':'large-fixed-v1';
  expect(calc).toMatchObject({algorithmVersion:leBail?10:9,parameters:{settings:{decomposition:{solver}}}});
  expect(xrd).toMatchObject({engine_version:leBail?'apio-xrd-10':'apio-xrd-9',decomposition:{method,stop:'converged',intensity_rank:null,intensity_condition:null,correlations:null}});
  expect(xrd.decomposition!.groups.length).toBeGreaterThan(256);
  const sharingNotes=xrd.decomposition!.notes.filter(n=>n.startsWith('Fixed sharing objective gap:'));
  expect(sharingNotes).toHaveLength(leBail?1:0);
  if(leBail){
   expect(sharingNotes[0]).toContain('not a convergence test');
   expect(xrd.decomposition!.notes.find(n=>n.startsWith('Fixed sharing terminal diagnostics:'))).toMatch(/profile step .*; area iteration tolerance met/);
   expect(xrd.decomposition!.notes.some(n=>n.startsWith('Fixed sharing exact overlaps:'))).toBe(true);
  }
  expect(xrd.rwp_pct).toBeLessThan(.001);
  expect(saved.datasets[0].points).toEqual(project.datasets[0].points);
  await page.locator('input[type=file]').first().setInputFiles({name:'LargeFixedSaved.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();
  await page.getByRole('button',{name:'Data and results',exact:true}).click();
  await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();
  await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
  await expect(optIn).toBeChecked();
  if(leBail){
   const header=page.locator('.app-header'), activeId=id();
   const bytes=await writeWorkspace({id:id(),activeId,tabs:[{id:activeId,label:'Le Bail',project:saved}]});
   const workspace=await readWorkspace(bytes);
   expect(workspace.manifest.required).toContain('graph-1.15');
   expect(workspace.graph(activeId).calculations[0]).toEqual(calc);
   if(process.env.APIO_LARGE_LE_BAIL_WORKSPACE_FIXTURE)await writeFile(process.env.APIO_LARGE_LE_BAIL_WORKSPACE_FIXTURE,bytes);
   await panel.getByRole('spinbutton',{name:/^Gaussian FWHM/}).fill('.20');
   await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();
   await panel.getByRole('button',{name:'Apply',exact:true}).click();
   const updated=await save();
   const expected=(g:number)=>({algorithmVersion:10,parameters:{settings:{decomposition:{solver,gaussian_fwhm_deg:g}}}});
   expect(updated.calculations[0]).toMatchObject(expected(.20));
   expect(updated.datasets.map(d=>d.id)).toEqual(saved.datasets.map(d=>d.id));
   await header.getByRole('button',{name:'Undo',exact:true}).click();
   expect((await save()).calculations[0]).toMatchObject(expected(.18));
   await header.getByRole('button',{name:'Redo',exact:true}).click();
   expect((await save()).calculations[0]).toMatchObject(expected(.20));
  }
 }finally{for(const child of children.values())child.kill()}
});
