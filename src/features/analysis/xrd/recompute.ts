import type {ProjectDocument} from '../../../domain/model';
import {dependencyIndex} from '../../../domain/dependencies';
import {MathError} from '../../../domain/math';
import {recomputeIds,type CalculationPatch} from '../recalculation';
import {AnalysisWorkerClient,type AnalysisWorker} from '../workerClient';
import {XrdClient} from './client';
import {applyXrdFit,xrdRequest} from './operations';
import {calibrationRequest} from './calibration/request';
import {applyCalibration} from './calibration/operations';
import {applyBroadening,runBroadening,type BroadeningParameters} from './broadening/operations';
import {resolveXrdParameters} from './calibration/link';
import type {CalibrationParameters} from './calibration/types';
import type {XrdParameters} from './types';
import {assertXrdAlgorithmVersion,assertRefinementReport} from './refinementValidation';
import {assertDecompositionReport} from './decomposition';
import {assertExclusionSummary} from './exclusions';
/** Native and JS calculations share one topological, atomic recomputation. */
export async function recomputeWithXrd(p:ProjectDocument,targets:readonly string[]|undefined,signal:AbortSignal,factory?:()=>AnalysisWorker):Promise<CalculationPatch[]>{
 const index=dependencyIndex(p),promoted=targets?.map(id=>{const c=index.calculations.get(id);return c?.kind==='xrd-output'?String(c.parameters.masterCalculationId):id}),chosen=recomputeIds(p,promoted),client=new XrdClient(),legacy=new AnalysisWorkerClient(factory),patches=new Map<string,CalculationPatch>();
 let next=p;const abort=()=>{client.cancel();legacy.cancel()},check=()=>{if(signal.aborted)throw new DOMException('Cancelled','AbortError')};signal.addEventListener('abort',abort,{once:true});
 try{
  check();for(const original of index.order){
   if(!chosen.has(original.id)||patches.has(original.id))continue;check();const c=next.calculations.find(c=>c.id===original.id)!;
   if(c.kind==='xrd-calibration'){
    try{const params=c.parameters as unknown as CalibrationParameters,result=await client.run(calibrationRequest(next,`dataset:${c.sourceDatasetIds[0]}`,params));check();next=applyCalibration(next,`dataset:${c.sourceDatasetIds[0]}`,params,result,String(c.parameters.resultName??'Calibration'),c.id);const calculation=next.calculations.find(o=>o.id===c.id)!;patches.set(c.id,{calculation,datasetId:calculation.resultDatasetId!,points:next.datasets.find(d=>d.id===calculation.resultDatasetId)!.points});}
    catch(error){check();const calculation={...c,status:'invalid' as const,summary:{...c.summary,errorCode:error instanceof Error&&/^XRD_CALIBRATION_[A-Z_]+$/.test(error.message)?error.message:'XRD_CALIBRATION_FAILED'}};next={...next,calculations:next.calculations.map(o=>o.id===c.id?calculation:o)};patches.set(c.id,{calculation});}
   }else if(c.kind==='xrd-broadening'){
    try{
     if(c.algorithmVersion!==1)throw new Error('XRD_BROADENING_RECIPE');
     const params=c.parameters as unknown as BroadeningParameters,source='dataset:'+c.sourceDatasetIds[0],result=await runBroadening(next,source,params,client);check();
     next=applyBroadening(next,source,params,result,c.id);patches.set(c.id,{calculation:next.calculations.find(o=>o.id===c.id)!});
    }catch(error){check();const code=error instanceof Error&&/^XRD_BROADENING_[A-Z_]+$/.test(error.message)?error.message:'XRD_BROADENING_FAILED';
     const calculation={...c,status:'invalid' as const,summary:{...c.summary,errorCode:code}};
     next={...next,calculations:next.calculations.map(o=>o.id===c.id?calculation:o)};patches.set(c.id,{calculation});}
   }else if(c.kind==='xrd-fit'){
    const outputs=next.calculations.filter(o=>o.kind==='xrd-output'&&o.parameters.masterCalculationId===c.id);
    try{
     const params=resolveXrdParameters(next,c.parameters as unknown as XrdParameters,c.id);assertXrdAlgorithmVersion(params,c.algorithmVersion);
     if(c.data?.xrd)assertDecompositionReport(params,c.data.xrd);
     if(c.data?.xrd)assertRefinementReport(params,c.data.xrd.engine_version,c.data.xrd.refinement);
     if(c.data?.xrd)assertExclusionSummary(params,c.data.xrd.exclusions);
     const result=await client.run(xrdRequest(next,`dataset:${c.sourceDatasetIds[0]}`,params));check();
     next=applyXrdFit(next,`dataset:${c.sourceDatasetIds[0]}`,params,result,String(c.parameters.resultName??'XRD'),c.id);
     for(const id of [c.id,...outputs.map(o=>o.id)]){const calculation=next.calculations.find(o=>o.id===id)!;patches.set(id,{calculation,datasetId:calculation.resultDatasetId??undefined,points:next.datasets.find(d=>d.id===calculation.resultDatasetId)?.points});}
    }catch(error){check();const code=error instanceof MathError?error.code:error instanceof Error&&(['XRD_RECIPE_VERSION','XRD_ENGINE_MISMATCH','XRD_REFINEMENT'].includes(error.message)||/^XRD_(?:EXCLUSION|CALIBRATION|PROFILE|FCJ|DECOMPOSITION)_[A-Z_]+$/.test(error.message))?error.message:'XRD_CALCULATION_FAILED',ids=new Set([c.id,...outputs.map(o=>o.id)]);next={...next,calculations:next.calculations.map(o=>ids.has(o.id)?{...o,status:'invalid',summary:{...o.summary,errorCode:code}}:o)};for(const calculation of next.calculations.filter(o=>ids.has(o.id)))patches.set(calculation.id,{calculation});}
   }else if(c.kind!=='xrd-output'){
    if(c.sourceDatasetIds.some(did=>{const producer=next.calculations.find(o=>o.resultDatasetId===did);return producer&&producer.status!=='valid'})){const calculation={...c,status:'invalid' as const,summary:{...c.summary,errorCode:'MATH_DEPENDENCY_INVALID'}};next={...next,calculations:next.calculations.map(o=>o.id===c.id?calculation:o)};patches.set(c.id,{calculation});continue;}
    const response=await legacy.run({type:'recompute',project:next,targets:[c.id],exact:true});check();if(response.type==='recompute'){next=response.project;for(const patch of response.patches??[])patches.set(patch.calculation.id,patch);}
   }
  }
  check();return [...patches.values()];
 }finally{signal.removeEventListener('abort',abort);client.cancel();legacy.cancel();}
}
