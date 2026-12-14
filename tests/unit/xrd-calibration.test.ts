import {it,expect,vi} from 'vitest';
import {calibrationFixture} from '../fixtures/xrdCalibration';
import {calibrationRequest} from '../../src/features/analysis/xrd/calibration/request';
import {applyCalibration} from '../../src/features/analysis/xrd/calibration/operations';
import {serialize,deserialize,validateProject,validateEdit} from '../../src/domain/project';
import {writeWorkspace,readWorkspace} from '../../src/features/workspace/archive';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {tableObject} from '../../src/domain/diagramTable';
import {resolveXrdParameters,calibrationScopeOf} from '../../src/features/analysis/xrd/calibration/link';
import {xrdFixture} from '../fixtures/xrd';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {applyCalculationPatches,executeRecomputeJob} from '../../src/features/analysis/recalculation';
import {addCalculation,calculatePreview} from '../../src/features/analysis/operations';
import type {AnalysisWorker,WorkerRequest} from '../../src/features/analysis/workerClient';
import type {XrdRequest} from '../../src/features/analysis/xrd/types';
import variants from '../fixtures/xrd-calibration-variants.json' with {type:'json'};
import type {CalibrationResult} from '../../src/features/analysis/xrd/calibration/types';
import {assertCalibrationResult} from '../../src/features/analysis/xrd/calibration/validation';
import {datasetUnits} from '../../src/domain/dependencies';
import {defaultCalibrationParameters} from '../../src/features/analysis/xrd/calibration/request';

it('rejects forged rank and condition even for an exactly flat zero-error result',()=>{
 const {result:r}=calibrationFixture();r.request.observations=r.request.observations.slice(0,8).map((o,i)=>({...o,angle:30+i*1e-6,value:.01,sigma:null}));r.request.reference=[0,0,0];r.request.specimen_assumption='negligible';r.request.holdout_ids=[r.request.observations[2].id,r.request.observations[5].id];r.coefficients=[0,0,.01];r.covariance=null;r.covariance_model='residual-estimate';r.rank=3;r.condition=1;r.range=[30,30+7e-6];r.training_count=6;r.holdout_count=2;r.degrees_of_freedom=3;r.training_sse=0;r.rows=r.request.observations.map(o=>({id:o.id,angle:o.angle,role:r.request.holdout_ids.includes(o.id)?'holdout':'training',observed_squared:.01,reference_squared:0,instrument_squared:.01,predicted_squared:.01,residual:0,standardized:null}));r.validation={kind:'held-out-widths',relative_rms:0,maximum_standardized:null,within_range:true,passed:true};
 expect(()=>assertCalibrationResult(r)).toThrow('XRD_CALIBRATION_IDENTIFIABILITY');
 const f=calibrationFixture(r);expect(()=>applyCalibration(f.project,f.project.series[0].id,f.parameters,r,'Forged')).toThrow('XRD_CALIBRATION_IDENTIFIABILITY');
});

it('requires fresh confirmation after calibration instrument or optics changes',async()=>{
 const f=linkedFixture(),changed=structuredClone(f.result);changed.request.instrument='Different instrument';changed.request.conditions='Different optics';
 const params={...f.parameters,instrument:changed.request.instrument,conditions:changed.request.conditions},next=applyCalibration(f.next,f.next.series[0].id,params,changed,'Updated',f.next.calculations[0].id);
 expect(next.calculations.find(c=>c.kind==='xrd-fit')!.status).toBe('outdated');expect(validateProject(next).errors).toEqual([]);
 expect(()=>xrdRequest(next,f.fit.project.series[0].id,f.params)).toThrow('XRD_CALIBRATION_CONFIRM');
 const run=vi.spyOn(XrdClient.prototype,'run').mockRejectedValue(new Error('must not start'));
 try{const patches=await recomputeWithXrd(next,[next.calculations.find(c=>c.kind==='xrd-fit')!.id],new AbortController().signal,factory);expect(run).not.toHaveBeenCalled();expect(patches[0].calculation.summary.errorCode).toBe('XRD_CALIBRATION_CONFIRM')}finally{run.mockRestore()}
 const confirmed={...f.params,calibrationScope:calibrationScopeOf(changed.request)};expect(()=>xrdRequest(next,f.fit.project.series[0].id,confirmed)).not.toThrow();
});

it('refreshes coefficients under unchanged conditions without requiring redundant confirmation',()=>{
 const f=linkedFixture(),updated=calibrationFixture(variants.find(v=>v.mode==='coefficient-update')!.result as CalibrationResult),sourceId=f.next.datasets[0].id;
 const edited={...f.next,datasets:f.next.datasets.map(d=>d.id===sourceId?{...d,points:updated.project.datasets[0].points}:d)},next=applyCalibration(edited,`dataset:${sourceId}`,updated.parameters,updated.result,'Updated',f.next.calculations[0].id);
 expect(next.calculations.find(c=>c.kind==='xrd-fit')!.status).toBe('outdated');expect(validateProject(next).errors).toEqual([]);
 expect(xrdRequest(next,f.fit.project.series[0].id,f.params).request.settings.instrument).toEqual(updated.result.coefficients);expect(updated.result.coefficients).not.toEqual(f.result.coefficients);
});

it('does not visit oversized source rows while preparing default holdouts',()=>{
 const points=new Proxy([],{get(_target,key){if(key==='length')return 200000;throw new Error('must not visit oversized input')}});
 expect(()=>defaultCalibrationParameters(points)).not.toThrow();expect(defaultCalibrationParameters(points).holdout_ids).toEqual([]);
});

it('reopens real Rust FWHM, unknown-error and near-exact records without inventing precision',()=>{
 for(const {mode,result} of variants){
  const f=calibrationFixture(result as CalibrationResult);expect(()=>assertCalibrationResult(f.result),mode).not.toThrow();
  const next=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,mode);expect(validateProject(next).errors,mode).toEqual([]);expect(deserialize(serialize(next)).project.calculations[0].data?.xrdCalibration).toEqual(f.result);
  expect(datasetUnits(next,next.calculations[0].resultDatasetId!)).toEqual({x:'° 2θ',y:f.parameters.squared_input?'°²':'°'});
  if(mode==='exact')expect(f.result.covariance).toBeNull();
 }
});

it('retains exact width observations and a numeric calibration record through APH1.8/workspace/Undo',async()=>{
 const {project,parameters,result}=calibrationFixture();project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}])];
 expect(calibrationRequest(project,project.series[0].id,parameters).request).toEqual(result.request);
 const history=new History(project);history.execute('AddCalculation',p=>applyCalibration(p,p.series[0].id,parameters,result,'Instrument widths'));
 const next=history.current;expect(next.schemaVersion).toBe('1.8.0');expect(validateProject(next).errors).toEqual([]);
 expect(next.datasets[0]).toEqual(project.datasets[0]);expect(next.calculations[0].data?.xrdCalibration).toEqual(result);
 expect(deserialize(serialize(next)).project).toEqual(next);
 history.undo();expect(history.current).toBe(project);history.redo();expect(history.current).toBe(next);
 const tab=id(),archive=await readWorkspace(await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Calibration',project:next}]}));
 expect(archive.manifest.required).toContain('graph-1.8');expect(archive.graph(tab).calculations[0].data?.xrdCalibration).toEqual(result);
});

function linkedFixture(){
 const f=calibrationFixture(),cal=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Calibration'),fit=xrdFixture();
 fit.project.datasets[0].points=fit.project.datasets[0].points.map((p,i)=>({...p,x:20+100*i/79}));fit.result.x=fit.project.datasets[0].points.map(p=>p.x);
 const project={...cal,datasets:[...cal.datasets,...fit.project.datasets],series:[...cal.series,...fit.project.series]},params={...fit.parameters,calibrationId:cal.calculations[0].id,calibrationConditionsConfirmed:true,calibrationScope:calibrationScopeOf(f.result.request),settings:{...fit.parameters.settings,min_angle:20,max_angle:120}};
 const next=applyXrdFit(project,fit.project.series[0].id,params,fit.result,'Linked');return{...f,fit,next,params};
}
it('requires linked Voigt calibration to cover every retained reflection center and zero-shift bound',()=>{
 const f=linkedFixture();
 const params={...f.params,refinement:{version:1 as const,algorithm:'bounded-lm-v1' as const,overrides:[],links:[]},settings:{...f.params.settings,profile_model:'voigt' as const,min_angle:f.result.range[0]+1,max_angle:f.result.range[1]-1}};
 expect(()=>resolveXrdParameters(f.next,params)).toThrow('XRD_PROFILE_CALIBRATION_RANGE');
 params.settings.min_angle=f.result.range[0]+11;params.settings.max_angle=f.result.range[1]-11;
 expect(()=>resolveXrdParameters(f.next,params)).not.toThrow();
});
const factory=():AnalysisWorker=>({onmessage:null,onerror:null,terminate(){},postMessage(request:WorkerRequest){if(request.type!=='recompute')throw new Error('test expects recompute');const patches=executeRecomputeJob(request.job);queueMicrotask(()=>this.onmessage?.({data:{requestId:request.requestId,type:'recomputed',patches}} as MessageEvent))}});

it('recomputes calibration → linked fit/outputs → ordinary calculation in one atomic Undo command',async()=>{
 const f=linkedFixture(),master=f.next.calculations.find(c=>c.kind==='xrd-fit')!;
 expect(master.sourceDatasetIds).toEqual([f.fit.project.datasets[0].id,f.next.calculations[0].resultDatasetId]);
 expect(validateProject(f.next).errors).toEqual([]);
 let next=addCalculation(f.next,`dataset:${master.resultDatasetId}`,'moving-average',{window:3},calculatePreview('moving-average',Array.from(f.fit.result.x,(x,i)=>({x,y:f.fit.result.calculated[i]})),{window:3}),'Smoothed');
 next={...next,calculations:next.calculations.map(c=>({...c,status:'outdated' as const}))};
 const old=next.calculations.find(c=>c.id===master.id)!;(old.parameters.settings as typeof f.params.settings).instrument=[0,0,1];
 const actions:string[]=[],run=vi.spyOn(XrdClient.prototype,'run').mockImplementation((async(request:XrdRequest)=>{actions.push(request.action);if(request.action==='calibrate-widths')return structuredClone(f.result);if(request.action==='fit'){expect(request.request.settings.instrument).toEqual(f.result.coefficients);return structuredClone(f.fit.result)}throw new Error('Unexpected')}) as unknown as typeof XrdClient.prototype.run);
 try{
  const history=new History(next),patches=await recomputeWithXrd(next,[next.calculations[0].id],new AbortController().signal,factory);
  expect(next.calculations.every(c=>c.status==='outdated')).toBe(true);expect(actions).toEqual(['calibrate-widths','fit']);
  history.execute('RecomputeCalculations',p=>applyCalculationPatches(p,next,patches));expect(history.current.calculations.every(c=>c.status==='valid')).toBe(true);expect(validateProject(history.current).errors).toEqual([]);
  expect(history.current.calculations.map(c=>c.id)).toEqual(next.calculations.map(c=>c.id));expect(history.current.datasets.map(d=>d.points.map(p=>p.id))).toEqual(next.datasets.map(d=>d.points.map(p=>p.id)));
  expect((history.current.calculations.find(c=>c.id===master.id)!.parameters.settings as typeof f.params.settings).instrument).toEqual(f.result.coefficients);
  history.undo();expect(history.current).toBe(next);history.redo();expect(history.current.calculations.every(c=>c.status==='valid')).toBe(true);
 }finally{run.mockRestore()}
});

it('rejects forged coefficient snapshots and stops failed/cancelled calibration before dependent fitting',async()=>{
 const f=linkedFixture(),bad=structuredClone(f.next),master=bad.calculations.find(c=>c.kind==='xrd-fit')!;(master.parameters.settings as typeof f.params.settings).instrument=[0,0,1];expect(validateProject(bad).errors.join()).toContain('XRD_CALIBRATION_SCOPE');
 const stale={...f.next,calculations:f.next.calculations.map(c=>({...c,status:'outdated' as const}))};
 const run=vi.spyOn(XrdClient.prototype,'run').mockRejectedValue(new Error('XRD_CALIBRATION_IDENTIFIABILITY'));
 try{const patches=await recomputeWithXrd(stale,[stale.calculations[0].id],new AbortController().signal,factory);expect(run).toHaveBeenCalledTimes(1);expect(patches.every(p=>p.calculation.status==='invalid')).toBe(true);expect(stale.calculations.every(c=>c.status==='outdated')).toBe(true)}finally{run.mockRestore()}
 const controller=new AbortController(),cancelled=vi.spyOn(XrdClient.prototype,'run').mockImplementation((async()=>{controller.abort();return structuredClone(f.result)}) as unknown as typeof XrdClient.prototype.run);
 try{await expect(recomputeWithXrd(stale,[stale.calculations[0].id],controller.signal,factory)).rejects.toHaveProperty('name','AbortError');expect(cancelled).toHaveBeenCalledTimes(1)}finally{cancelled.mockRestore()}
 expect(()=>xrdRequest(stale,f.fit.project.series[0].id,f.params)).toThrow('XRD_CALIBRATION_STALE');
});

it('rejects forged row, curve, covariance, applicability, method and recipe records',()=>{
 const {project,parameters,result}=calibrationFixture(),next=applyCalibration(project,project.series[0].id,parameters,result,'Calibration');
 for(const field of ['row','curve','coefficient','covariance','range','version','recipe','summary','source'] as const){
  const bad=structuredClone(next),c=bad.calculations[0],r=c.data!.xrdCalibration!;
  if(field==='row')r.rows[0].residual+=.01;
  if(field==='curve')bad.datasets[1].points[0].y+=.01;
  if(field==='coefficient')r.coefficients[0]+=.01;
  if(field==='covariance')r.covariance![0][0]=-1;
  if(field==='range')r.range[0]+=1;
  if(field==='version')Object.assign(r,{engine_version:'future'});
  if(field==='recipe')c.parameters.wavelength=1;
  if(field==='summary')r.validation.passed=false;
  if(field==='source')bad.datasets[0].points[0].x+=.001;
  expect(validateProject(bad).errors.length,field).toBeGreaterThan(0);
  expect(validateEdit(next,bad).errors.length,field).toBeGreaterThan(0);
 }
 const edited=structuredClone(next);edited.datasets[0].points[0].y+=.01;edited.calculations[0].status='outdated';
 expect(validateProject(edited).errors).toEqual([]);
 expect(()=>applyCalibration(edited,edited.series[0].id,parameters,result,'Wrong source',edited.calculations[0].id)).toThrow('XRD_CALIBRATION_SOURCE');
});

it('links only a current compatible calibration, with explicit condition confirmation and coefficient snapshot',()=>{
 const f=calibrationFixture(),cal=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Calibration'),fit=xrdFixture();
 const project={...cal,datasets:[...cal.datasets,...fit.project.datasets],series:[...cal.series,...fit.project.series]},cid=cal.calculations[0].id;
 const parameters={...fit.parameters,calibrationId:cid,calibrationConditionsConfirmed:true,calibrationScope:calibrationScopeOf(f.result.request),settings:{...fit.parameters.settings,min_angle:20,max_angle:120}};
 expect(resolveXrdParameters(project,parameters).settings.instrument).toEqual(f.result.coefficients);
 for(const bad of [{...parameters,calibrationConditionsConfirmed:false},{...parameters,settings:{...parameters.settings,wavelength:1}},{...parameters,settings:{...parameters.settings,min_angle:1}},{...parameters,settings:{...parameters.settings,wavelength2:1.5444,ratio:.5}}])expect(()=>resolveXrdParameters(project,bad)).toThrow();
 const stale={...project,calculations:project.calculations.map(c=>({...c,status:'outdated' as const}))};expect(()=>resolveXrdParameters(stale,parameters)).toThrow('XRD_CALIBRATION_STALE');
});
