import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { expect,test,type Page } from '@playwright/test';
import { addPairs,createProject } from '../../src/domain/model';
import type { JointStructureRequest } from '../../src/features/analysis/xrd/jointStructureTransport';
import { installXrdBridge } from '../fixtures/xrdBridge';

const wavelength=1.5406,width=.26;
const lines:readonly [readonly [number,number,number],number][]=[
 [[1,0,1],.87],[[1,1,1],1.12],[[2,0,0],.78],[[2,1,0],1.33],[[2,1,1],1.01],[[3,0,1],.63],
];
function reference(x:number,a:number,dx?:number){
 return lines.reduce((sum,[[h,k,l],lp])=>{
  const q2=(h*h+k*k+l*l)/(a*a),s2=q2*.25;
  const f=1.14069998+[6.29150009,3.03530002,1.98909998,1.54100001].reduce((v,z,j)=>
      v+z*Math.exp(-[2.43860006,32.3336983,.678499997,81.6937027][j]*s2),0);
  const interference=dx===undefined?1:2+2*Math.cos(2*Math.PI*(h*dx+k*.296+l*.335));
  const center=2*Math.asin(wavelength*Math.sqrt(q2)/2)*180/Math.PI;
  const kappa=4*Math.log(2)/(width*width);
  return sum+2*lp*f*f*interference*Math.sqrt(kappa/Math.PI)*Math.exp(-kappa*(x-center)**2);
 },0);
}
function cif(name:string,a:number,two:boolean){return`data_${name}
_cell_length_a ${a}
_cell_length_b ${a}
_cell_length_c ${a}
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_space_group_symop_operation_xyz
'x,y,z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
Si1 Si 0 0 0 1 0
${two?'Si2 Si 0.217 0.296 0.335 1 0\n':''}`;}
function native(exe:string,wire:unknown):{result?:string;error?:string}{
 try{
  const out=execFileSync(exe,['--apio-xrd-worker'],{input:JSON.stringify(wire),encoding:'utf8',windowsHide:true,timeout:20000});
  const result=out.split(/\r?\n/).find(s=>s.startsWith('R'))?.slice(1);
  return result?{result}:{error:'Missing result'};
 }catch(e){const fail=e as {stdout?:string;message?:string};return{error:fail.stdout?.trim().replace(/^E/,'')||fail.message||'Native worker error'};}
}
function projectAndRecipe(exe:string){
 const inputs=[cif('first',5.67,true),cif('second',4.81,false)] as const;
 const reflections=lines.flatMap(([[h,k,l],lp])=>[[h,k,l],[-h,-k,-l]].map(v=>({hkl:v as [number,number,number],lorentz_polarization:lp})));
 const points=Array.from({length:901},(_,i)=>{
  const x=15+.065*i,background=15+.1*x;
  return {x,y:background+2.3*reference(x,5.67*1.0017,.235)+1.4*reference(x,4.81*.9978),errorY:2};
 });
 const p=addPairs(createProject(),points,'Independent two-phase control');
 const current=p.datasets[0].points;
 const parameter=(i:0|1):JointStructureRequest['phases'][0]=>{
   const r=native(exe,{action:'inspect-structure-v1',request:{version:1,cif:inputs[i]}});
   if(!r.result)throw new Error(r.error);
   const report=JSON.parse(r.result);
   return {cif:inputs[i],source_sha256:report.source_sha256,operation_sha256:report.operation_sha256,
       dilation_bounds:[.994,1.006],reflections};
 };
 const request:JointStructureRequest={version:1,phases:[parameter(0),parameter(1)],
  x_deg:current.map(p=>p.x),intensity:current.map(p=>p.y),fixed_background:current.map(p=>15+.1*p.x),
  sigma:current.map(()=>2),held_out:current.map(({x})=>x>=26.55&&x<=27.65||x>=37.3&&x<=38.6||x>=45.8&&x<=47.4),
  geometry:{wavelength_a:wavelength,gaussian_fwhm_deg:width,lorentzian_fwhm_deg:0},
  coordinate:{phase:0,site:1,direction:0,bounds:[-.03,.04]}};
 return {p,request,inputs};
}
async function installPilotBridge(page:Page){
  await installXrdBridge(page);
  await page.evaluate(()=>{
   const api=Reflect.get(window,'__TAURI_INTERNALS__'),original=api.invoke;
   const jobs=new Map<string,{result?:string;error?:string;exportOnly:boolean}>();
   const savedCif={cancel:false,copies:[] as {text:string;sha:string}[],rendererReads:0};
   Reflect.set(window,'jointPilotSavedCif',savedCif);
   api.invoke=async(command:string,args:{requestId:string;request:{action:string}},options?:unknown)=>{
    const id=args?.requestId;
    if(command==='xrd_start'&&['fit-joint-structure-v1','export-joint-structure-cif-v1'].includes(args.request.action)){
     jobs.set(id,{...await Reflect.get(window,'jointPilotNative')(args.request),exportOnly:args.request.action==='export-joint-structure-cif-v1'});return;
    }
    const job=jobs.get(id);
    if(command==='xrd_poll'&&job)return {status:job.error?'error':'done',stage:'fit',error:job.error??null};
    if(command==='xrd_result'&&job?.result){
     if(job.exportOnly){savedCif.rendererReads++;throw new Error('XRD_CIF_SAVE_ONLY');}
     return new TextEncoder().encode(job.result).buffer;
    }
    if(command==='xrd_save_cif_copy'&&job?.exportOnly&&job.result){
     const result=JSON.parse(job.result);
     if(savedCif.cancel)return null;
     savedCif.copies.push({text:result.cif,sha:result.fit.source_sha256});
     return {source_sha256:result.fit.source_sha256,fit_request_sha256:result.fit.request_sha256,output_sha256:result.output_sha256};
    }
    if(command==='xrd_cancel'&&jobs.delete(id))return;
    return original(command,args,options);
   };
  });
}
for(const theme of ['light','dark'] as const){
 test(`two-phase pilot stays read-only and fits the compact ${theme} panel`,async({page},info)=>{
  const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Set the native worker');
  const {p,request,inputs}=projectAndRecipe(exe!);
  const calls:string[]=[];
  await page.exposeFunction('jointPilotNative',(wire:{action:string})=>{
   calls.push(wire.action);
   const fitFixture=process.env.APIO_JOINT_CIF_BROKER_FIXTURE;
   if(theme==='light'&&fitFixture&&wire.action==='fit-joint-structure-v1')writeFileSync(fitFixture,JSON.stringify(wire));
   return native(exe!,wire);
  });
  await page.addInitScript(theme=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme})),theme);
  await page.goto('/');
  await page.locator('input[type=file]').first().setInputFiles({name:'Joint control.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
  await installPilotBridge(page);
  await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
  await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel');
  await panel.locator('input[type=file][accept*=\x22.cif\x22]').setInputFiles(inputs.map((text,i)=>({name:`Phase ${i+1}.cif`,mimeType:'text/plain',buffer:Buffer.from(text)})));
  await panel.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');
  await panel.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
  const pilot=panel.locator('.xrd-joint-pilot');
  const summary=pilot.locator('summary');
  await expect(summary).toBeVisible();await summary.focus();await summary.press('Enter');
  const upload=pilot.getByLabel('Open recipe (.json)');
  const put=async(q:JointStructureRequest)=>upload.setInputFiles({name:'reviewed.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(q))});
  const bad=structuredClone(request);bad.intensity[3]+=1;await put(bad);
  await expect(pilot.getByRole('alert')).toContainText('does not match');
  expect(calls).toEqual([]);
  await put(request);
  await pilot.getByRole('button',{name:'Run check',exact:true}).click();
  await expect(pilot).toContainText('A locally supported fit was found.');
  await expect(pilot).toContainText('Held-point error:');
  expect(calls).toEqual(['fit-joint-structure-v1']);
  await expect(pilot.getByRole('button',{name:'Add result'})).toHaveCount(0);
  await pilot.screenshot({path:info.outputPath(`joint-pilot-${theme}.png`)});
  await page.setViewportSize({width:840,height:680});
  await expect(pilot).toBeVisible();
  expect(await pilot.evaluate(el=>el.scrollWidth<=el.clientWidth+1)).toBe(true);
  await pilot.screenshot({path:info.outputPath(`joint-pilot-compact-${theme}.png`)});
  const copyActions=pilot.locator('.xrd-joint-copy-actions');
  await expect(copyActions.getByRole('button')).toHaveCount(2);
  await copyActions.scrollIntoViewIfNeeded();
  expect(await copyActions.evaluate(el=>el.scrollWidth<=el.clientWidth+1)).toBe(true);
  await copyActions.screenshot({path:info.outputPath("joint-cif-actions-"+theme+".png")});
  if(theme==='light'){
   await pilot.getByRole('button',{name:'Save CIF copy for phase 1: Phase 1',exact:true}).click();
   await expect(pilot.getByRole('status')).toContainText('New CIF copy saved: Phase 1');
   const copy=await page.evaluate(()=>Reflect.get(window,'jointPilotSavedCif').copies[0]) as {text:string;sha:string};
   expect(copy.sha).toBe(request.phases[0].source_sha256);
   expect(copy.text).not.toBe(inputs[0]);
   expect(Number(/_cell_length_a (\S+)/.exec(copy.text)![1])).toBeCloseTo(5.67*1.0017,8);
   await page.evaluate(()=>{Reflect.get(window,'jointPilotSavedCif').cancel=true;});
   await pilot.getByRole('button',{name:'Save CIF copy for phase 2: Phase 2',exact:true}).click();
   await expect(pilot.getByRole('button',{name:'Save report to project',exact:true})).toBeEnabled();
   const state=await page.evaluate(()=>Reflect.get(window,'jointPilotSavedCif')) as {copies:unknown[];rendererReads:number};
   expect(state.copies).toHaveLength(1);
   expect(state.rendererReads).toBe(0);
   await pilot.getByRole('button',{name:'Save report to project',exact:true}).click();
   const savedPanel=panel.locator('.xrd-joint-saved');
   await expect(savedPanel).toContainText('Saved structural report');
   const header=page.locator('.app-header');
   await header.getByRole('button',{name:'Undo',exact:true}).click();
   await expect(savedPanel).toHaveCount(0);
   await header.getByRole('button',{name:'Redo',exact:true}).click();
   await expect(savedPanel).toContainText('Saved structural report');
   await header.getByRole('button',{name:'Save',exact:true}).click();
   await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
   const text=await page.evaluate(()=>new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved)));
   const saved=JSON.parse(text);
   expect(saved.datasets).toEqual(p.datasets);
   expect(saved.calculations).toEqual(p.calculations);
   expect(saved.schemaVersion).toBe(p.schemaVersion);
   expect(saved.extensions.apioJointStructurePilotV1.request.phases.map((q:{cif:string})=>q.cif)).toEqual(inputs);
   expect(saved.extensions.apioJointStructurePilotV1.report.result.status).toBe('supported-local');
   await page.reload();
   await page.locator('input[type=file]').first().setInputFiles({name:'Joint control reopened.aph',mimeType:'application/json',buffer:Buffer.from(text)});
   await installPilotBridge(page);
   await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
   await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
   await expect(savedPanel).toContainText('Saved structural report');
   await savedPanel.locator('summary').click();
   await expect(savedPanel).toContainText('0.018');
   await expect(savedPanel).toContainText('Not recalculated on opening');
   expect(calls).toEqual(['fit-joint-structure-v1','export-joint-structure-cif-v1','export-joint-structure-cif-v1']);
   await savedPanel.getByRole('button',{name:'Save CIF copy for phase 2: Phase 2',exact:true}).click();
   await expect(savedPanel.getByRole('status')).toContainText('New CIF copy saved: Phase 2');
   const replay=await page.evaluate(()=>Reflect.get(window,'jointPilotSavedCif')) as {copies:{text:string;sha:string}[];rendererReads:number};
   expect(replay.copies[0].sha).toBe(request.phases[1].source_sha256);
   expect(replay.rendererReads).toBe(0);
   expect(calls.at(-1)).toBe('export-joint-structure-cif-v1');
  }

 });
}
