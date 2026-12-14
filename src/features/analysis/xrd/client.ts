import {startXrdArchive,startXrdArchivePreview} from '../../../platform/files';
import {invoke,isTauri} from '@tauri-apps/api/core';
import type {ImportedXrdScan,XrdRequest,XrdResult,XrdParameterSpec,XrdSettings} from './types';
import type {RmrslnProject} from './rmrsln/types';
import {readArchiveReplay,validateArchiveReplayRequest,type ArchiveReplay} from './rmrsln/replayTransport';
import type {CalibrationRequest,CalibrationResult} from './calibration/types';
import type {BroadeningResult} from './broadening/types';
import {assertBroadeningResult} from './broadening/validation';
import {resourceHash} from '../../../platform/storedZip';
import {
 assertStructureInspectReport,wireStructureInspectRequest,type StructureInspectReport,
 assertFixedAdpStructureInspectReport,wireFixedAdpStructureInspectRequest,type FixedAdpStructureInspectReport,
} from './structureInspectTransport';
import {
 assertStructureFitReport,wireStructureFitRequest,type StructureFitReport,type StructureFitRequest,
 assertFixedAdpStructureFitReport,wireFixedAdpStructureFitRequest,type FixedAdpStructureFitReport,
 assertCatalogBoundStructureFitReport,wireCatalogBoundStructureFitRequest,type CatalogBoundStructureFitReport,
} from './structureTransport';
import {
 CIF_COPY_ACTION,JOINT_CIF_COPY_ACTION,saveLiveStructureCif,wireJointStructureCifCopy,wireStructureCifCopy,type StructureCifCopyJob,type StructureCifCopyReceipt,
} from './structureCifCopy';
import {
 assertStructureCatalogSummary,wireStructureCatalogRequest,type StructureCatalogSummary,
 assertFixedAdpStructureCatalogSummary,wireFixedAdpStructureCatalogRequest,type FixedAdpStructureCatalogSummary,
} from './structureCatalogTransport';
import {assertJointStructureReport,wireJointStructureRequest,type JointStructureReport,type JointStructureRequest} from './jointStructureTransport';
import {readVestaPreviewReport,wireVestaPreviewRequest,type VestaPreviewReport} from './vestaPreviewTransport';
export const nativeXrdAvailable=()=>isTauri();
type WorkerResult=XrdResult|ImportedXrdScan[]|XrdParameterSpec[]|CalibrationResult|RmrslnProject|ArchiveReplay|BroadeningResult
 |StructureInspectReport|StructureFitReport|FixedAdpStructureInspectReport|FixedAdpStructureFitReport|CatalogBoundStructureFitReport|StructureCatalogSummary|FixedAdpStructureCatalogSummary|VestaPreviewReport|JointStructureReport;
type Active={id:string;controller:AbortController;worker?:Worker;started?:boolean;release?:Promise<void>};
// The native broker owns one process. Wait for requested releases even when
// parameter inspection and fitting use different client instances.
let pendingReleases:Promise<void>=Promise.resolve();
function release(active:Active):Promise<void>{
 if(!active.started)return Promise.resolve();
 if(!active.release){
  pendingReleases=pendingReleases.then(()=>invoke<void>('xrd_cancel',{requestId:active.id})).catch(()=>{});
  active.release=pendingReleases;
 }
 return active.release;
}
/** Preserve exact source Float64 values through JSON/Tauri and worker parsing.
 * Historical numeric requests are deliberately unchanged. */
function wireRequest(request:XrdRequest){
 if(request.action==='preview-vesta-operations-v1')return wireVestaPreviewRequest(request.request);
 if(request.action==='summarize-structure-catalog-fixed-adp-v1')return wireFixedAdpStructureCatalogRequest(request.request);
 if(request.action==='summarize-structure-catalog-v1')return wireStructureCatalogRequest(request.request);
 if(request.action==='inspect-structure-v1')return wireStructureInspectRequest(request.request);
 if(request.action==='fit-structure-v1')return wireStructureFitRequest(request.request);
 if(request.action==='fit-joint-structure-v1')return wireJointStructureRequest(request.request);
 if(request.action==='inspect-structure-fixed-adp-v1')return wireFixedAdpStructureInspectRequest(request.request);
 if(request.action==='fit-structure-fixed-adp-catalog-v1')return wireCatalogBoundStructureFitRequest(request.request);
 if(request.action==='fit-structure-fixed-adp-v1')return wireFixedAdpStructureFitRequest(request.request);
 const decimal=(v:number)=>{
  if(request.action==='estimate-broadening-v1'&&!Number.isFinite(v))throw new Error('XRD_BROADENING_NUMERIC');
  return Object.is(v,-0)?'-0':String(v);
 };
 const geometry=(s:XrdSettings)=>s.decomposition?{...s,decomposition:{...s.decomposition,gaussian_fwhm_deg:decimal(s.decomposition.gaussian_fwhm_deg),lorentzian_fwhm_deg:decimal(s.decomposition.lorentzian_fwhm_deg)}}:s.fcj_geometry?{...s,fcj_geometry:{...s.fcj_geometry,radius_mm:decimal(s.fcj_geometry.radius_mm),sample_height_mm:decimal(s.fcj_geometry.sample_height_mm),detector_height_mm:decimal(s.fcj_geometry.detector_height_mm)}}:s;
 const spectrum=(s:XrdSettings)=>s.radiation_lines?{...geometry(s),wavelength:decimal(s.wavelength),radiation_lines:s.radiation_lines.map(line=>({wavelength_a:decimal(line.wavelength_a),relative_intensity:decimal(line.relative_intensity)}))}:geometry(s);
 if(request.action==='parameters'&&(request.settings.profile_model==='fcj-voigt'||request.settings.radiation_lines))return{...request,settings:spectrum(request.settings)};
 const calibration=(r:CalibrationRequest)=>({...r,observations:r.observations.map(o=>({...o,angle:decimal(o.angle),value:decimal(o.value),sigma:o.sigma===null?null:decimal(o.sigma)})),reference:r.reference.map(decimal),wavelength:decimal(r.wavelength),tolerance:decimal(r.tolerance)});
 if(request.action==='calibrate-widths')return{action:request.action,request:calibration(request.request)};
 if(request.action==='estimate-broadening-v1'){
  const r=request.request,n=r.x_deg.length;
  if(n<41||n>200000||r.intensity.length!==n||r.sigma.length!==n)throw new Error('XRD_BROADENING_OBSERVATIONS');
  if(r.wavelengths_a.length!==1)throw new Error('XRD_BROADENING_SINGLE_LINE');
  if(r.peaks.length<5||r.peaks.length>512||r.held_out.length>r.peaks.length||r.calibration.observations.length>512||r.calibration.holdout_ids.length>512||r.calibration.reference.length!==3||r.peaks.some(p=>p.range_deg.length!==2))throw new Error('XRD_BROADENING_REQUEST_LIMIT');
  return{action:request.action,request:{...r,x_deg:r.x_deg.map(decimal),intensity:r.intensity.map(decimal),sigma:r.sigma.map(decimal),
   peaks:r.peaks.map(p=>({center_deg:decimal(p.center_deg),range_deg:p.range_deg.map(decimal)})),
   wavelengths_a:r.wavelengths_a.map(decimal),zero_bound_deg:decimal(r.zero_bound_deg),calibration:calibration(r.calibration)}};
 }
 if(request.action!=='fit'||!request.request.settings.excluded_ranges?.length&&!request.request.settings.profile_model)return request;
 const r=request.request;
 return{action:'fit',request:{...r,x:r.x.map(decimal),y:r.y.map(decimal),weights:r.weights?.map(decimal)??null,settings:{...spectrum(r.settings),min_angle:decimal(r.settings.min_angle),max_angle:decimal(r.settings.max_angle),excluded_ranges:r.settings.excluded_ranges?.map(([a,b])=>[decimal(a),decimal(b)])}}};
}
export class XrdClient {
 private active?:Active;
 async run(request:Extract<XrdRequest,{action:'rmrsln'}>,progress?:(stage:string)=>void):Promise<RmrslnProject>;
 async run(request:Extract<XrdRequest,{action:'rmrsln-preview-v1'}>,progress?:(stage:string)=>void):Promise<ArchiveReplay>;
 async run(request:Extract<XrdRequest,{action:'estimate-broadening-v1'}>,progress?:(stage:string)=>void):Promise<BroadeningResult>;
 async run(request:Extract<XrdRequest,{action:'calibrate-widths'}>,progress?:(stage:string)=>void):Promise<CalibrationResult>;
 async run(request:Extract<XrdRequest,{action:'fit'}>,progress?:(stage:string)=>void):Promise<XrdResult>;
 async run(request:Extract<XrdRequest,{action:'read'}>,progress?:(stage:string)=>void):Promise<ImportedXrdScan[]>;
 async run(request:Extract<XrdRequest,{action:'parameters'}>,progress?:(stage:string)=>void):Promise<XrdParameterSpec[]>;
 async run(request:Extract<XrdRequest,{action:'preview-vesta-operations-v1'}>,progress?:(stage:string)=>void):Promise<VestaPreviewReport>;
 async run(request:Extract<XrdRequest,{action:'inspect-structure-v1'}>,progress?:(stage:string)=>void):Promise<StructureInspectReport>;
 async run(request:Extract<XrdRequest,{action:'fit-structure-v1'}>,progress?:(stage:string)=>void):Promise<StructureFitReport>;
 async run(request:Extract<XrdRequest,{action:'inspect-structure-fixed-adp-v1'}>,progress?:(stage:string)=>void):Promise<FixedAdpStructureInspectReport>;
 async run(request:Extract<XrdRequest,{action:'fit-structure-fixed-adp-v1'}>,progress?:(stage:string)=>void):Promise<FixedAdpStructureFitReport>;
 async run(request:Extract<XrdRequest,{action:'summarize-structure-catalog-v1'}>,progress?:(stage:string)=>void):Promise<StructureCatalogSummary>;
 async run(request:Extract<XrdRequest,{action:'summarize-structure-catalog-fixed-adp-v1'}>,progress?:(stage:string)=>void):Promise<FixedAdpStructureCatalogSummary>;
 async run(request:Extract<XrdRequest,{action:'fit-structure-fixed-adp-catalog-v1'}>,progress?:(stage:string)=>void):Promise<CatalogBoundStructureFitReport>;
 async run(request:Extract<XrdRequest,{action:'fit-joint-structure-v1'}>,progress?:(stage:string)=>void):Promise<JointStructureReport>;
 async run(input:XrdRequest,progress?:(stage:string)=>void):Promise<WorkerResult>{
  this.cancel();if(!nativeXrdAvailable())throw new Error('XRD_NATIVE_REQUIRED');
  // Untyped callers must not route a native-only export through xrd_result.
  const action:string=input.action;
  if(action===CIF_COPY_ACTION||action===JOINT_CIF_COPY_ACTION)throw new Error('XRD_CIF_SAVE_REQUIRED');
  const request=input.action==='preview-vesta-operations-v1'||input.action==='inspect-structure-v1'||input.action==='fit-structure-v1'
   ||input.action==='inspect-structure-fixed-adp-v1'||input.action==='fit-structure-fixed-adp-v1'||input.action==='fit-structure-fixed-adp-catalog-v1'
   ||input.action==='fit-joint-structure-v1'||input.action==='summarize-structure-catalog-v1'||input.action==='summarize-structure-catalog-fixed-adp-v1'?structuredClone(input):input;
  return this.withWorker(request,progress,(active,check)=>this.readResult(request,active,check));
 }
 /** Recompute the reviewed scalar fit, then request native Save As while the
  * completed worker result is still owned by the same broker session.
  * Null means the dialog was dismissed without writing. AbortError means
  * this caller left the session; native publication may have won the race. */
 async saveStructureCifCopy(fit:StructureFitRequest,report:StructureFitReport,progress?:(stage:string)=>void):Promise<StructureCifCopyReceipt|null>{
  this.cancel();if(!nativeXrdAvailable())throw new Error('XRD_NATIVE_REQUIRED');
  const job=wireStructureCifCopy(fit,report);
  return this.withWorker(job,progress,active=>saveLiveStructureCif(job,active.id,active.controller.signal));
 }
 async saveJointStructureCifCopy(fit:JointStructureRequest,report:JointStructureReport,phase:0|1,progress?:(stage:string)=>void):Promise<StructureCifCopyReceipt|null>{
  this.cancel();if(!nativeXrdAvailable())throw new Error('XRD_NATIVE_REQUIRED');
  const job=wireJointStructureCifCopy(fit,report,phase);
  return this.withWorker(job,progress,active=>saveLiveStructureCif(job,active.id,active.controller.signal));
 }
 private async withWorker<T>(request:XrdRequest|StructureCifCopyJob,progress:((stage:string)=>void)|undefined,
  consume:(active:Active,check:()=>void)=>Promise<T>):Promise<T>{
  const active:Active={id:crypto.randomUUID(),controller:new AbortController()};this.active=active;
  const signal=active.controller.signal,check=()=>{if(signal.aborted)throw new DOMException('Cancelled','AbortError')};
  const wait=()=>new Promise<void>((resolve,reject)=>{const abort=()=>{clearTimeout(timer);reject(new DOMException('Cancelled','AbortError'))};const timer=setTimeout(()=>{signal.removeEventListener('abort',abort);resolve()},200);signal.addEventListener('abort',abort,{once:true});if(signal.aborted)abort()});
  let value:T;
  try{
   if(request.action==='rmrsln-preview-v1')validateArchiveReplayRequest(request.request);
   const wire=request.action===CIF_COPY_ACTION||request.action===JOINT_CIF_COPY_ACTION?request:request.action==='rmrsln'||request.action==='rmrsln-preview-v1'?null:wireRequest(request);
   const reviewed=request.action===CIF_COPY_ACTION||request.action==='fit-structure-fixed-adp-catalog-v1'?request.request.fit
     :request.action==='fit-structure-fixed-adp-v1'||request.action==='summarize-structure-catalog-fixed-adp-v1'?request.request:null;
   if(reviewed){
    const sha=await resourceHash(new TextEncoder().encode(reviewed.cif));check();
    if(sha!==reviewed.source_sha256)throw new Error('XRD_STRUCTURE_STALE');
   }
   if(request.action==='fit-joint-structure-v1'||request.action===JOINT_CIF_COPY_ACTION){
    const phases=request.action===JOINT_CIF_COPY_ACTION?request.request.fit.phases:request.request.phases;
    for(const phase of phases){
     const sha=await resourceHash(new TextEncoder().encode(phase.cif));check();
     if(sha!==phase.source_sha256)throw new Error('XRD_STRUCTURE_STALE');
    }
   }
   // A different client can start releasing while hashing or waiting.
   let barrier:Promise<void>;
   do{barrier=pendingReleases;await barrier;check()}while(barrier!==pendingReleases);
   active.started=true;
   if(request.action==='rmrsln')await startXrdArchive(request.bytes,active.id,request.branch,signal);
   else if(request.action==='rmrsln-preview-v1'){
    const r=request.request;await startXrdArchivePreview(r.bytes,active.id,r.branch,r.archiveSha256,signal);
   }
   else await invoke('xrd_start',{requestId:active.id,request:wire});
   check();
   for(;;){
    check();const state=await invoke<{status:string;stage:string;error:string|null}>('xrd_poll',{requestId:active.id});check();
    progress?.(state.stage);check();
    if(state.status==='error'||state.error!=null)throw new Error(state.error??'XRD_WORKER_FAILED');
    if(state.status==='done')break;
    if(state.status!=='running')throw new Error('XRD_INVALID_RESPONSE');
    await wait();
   }
   value=await consume(active,check);
  }catch(error){
   check();
   if((request.action===CIF_COPY_ACTION||request.action===JOINT_CIF_COPY_ACTION)&&typeof error==='string')throw new Error(error);
   throw error;
  }finally{active.worker?.terminate();await release(active);if(this.active===active)this.active=undefined;}
  check();return value;
 }
 private async readResult(request:XrdRequest,active:Active,check:()=>void):Promise<WorkerResult>{
   const signal=active.controller.signal;
   const raw=await invoke<ArrayBuffer|number[]>('xrd_result',{requestId:active.id});check();
   const bytes=raw instanceof ArrayBuffer?raw:Uint8Array.from(raw).buffer;
   const result=await new Promise<WorkerResult>((resolve,reject)=>{
    const worker=new Worker(new URL('./decode.worker.ts',import.meta.url),{type:'module'});active.worker=worker;
    const abort=()=>{worker.terminate();reject(new DOMException('Cancelled','AbortError'))};signal.addEventListener('abort',abort,{once:true});
    worker.onmessage=({data}:{data:{result:WorkerResult;error?:string}})=>{signal.removeEventListener('abort',abort);worker.terminate();if(data.error)reject(new Error(data.error));else resolve(data.result)};
    worker.onerror=()=>{signal.removeEventListener('abort',abort);worker.terminate();reject(new Error('XRD_INVALID_RESPONSE'))};
    worker.postMessage({bytes,fit:request.action==='fit'},[bytes]);if(signal.aborted)abort();
   });
   check();
   if(request.action==='estimate-broadening-v1')assertBroadeningResult(result,request.request);
   if(request.action==='rmrsln-preview-v1')return readArchiveReplay(result,request.request);
   if(request.action==='preview-vesta-operations-v1'){
    const preview=await readVestaPreviewReport(result,request.request.cif);check();return preview;
   }
   if(request.action==='inspect-structure-v1'||request.action==='inspect-structure-fixed-adp-v1'){
    const sha=await resourceHash(new TextEncoder().encode(request.request.cif));check();
    if(request.action==='inspect-structure-fixed-adp-v1')assertFixedAdpStructureInspectReport(result,sha);
    else assertStructureInspectReport(result,sha);
   }
   if(request.action==='summarize-structure-catalog-fixed-adp-v1')assertFixedAdpStructureCatalogSummary(result,request.request);
   if(request.action==='summarize-structure-catalog-v1')assertStructureCatalogSummary(result,request.request);
   if(request.action==='fit-structure-v1')assertStructureFitReport(result,request.request);
   if(request.action==='fit-joint-structure-v1')assertJointStructureReport(result,request.request);
   if(request.action==='fit-structure-fixed-adp-catalog-v1')assertCatalogBoundStructureFitReport(result,request.request);
   if(request.action==='fit-structure-fixed-adp-v1')assertFixedAdpStructureFitReport(result,request.request);
   return result;
 }
 cancel(){const active=this.active;if(!active)return;this.active=undefined;active.controller.abort();active.worker?.terminate();void release(active);}
}
