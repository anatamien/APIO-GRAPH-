import type {ProjectDocument} from '../../../domain/model';
import {dependencyIndex} from '../../../domain/dependencies';
import {MathError} from '../../../domain/math';
import {recomputeIds,type CalculationPatch} from '../recalculation';
import {AnalysisWorkerClient,type AnalysisWorker} from '../workerClient';
import {XrdClient} from './client';
import {applyXrdFit,xrdRequest} from './operations';
import type {XrdParameters} from './types';
/** Native and JS calculations share one topological, atomic recomputation. */
export async function recomputeWithXrd(p:ProjectDocument,targets:readonly string[]|undefined,signal:AbortSignal,factory?:()=>AnalysisWorker):Promise<CalculationPatch[]>{
 const index=dependencyIndex(p),promoted=targets?.map(id=>{const c=index.calculations.get(id);return c?.kind==='xrd-output'?String(c.parameters.masterCalculationId):id}),chosen=recomputeIds(p,promoted),client=new XrdClient(),legacy=new AnalysisWorkerClient(factory),patches=new Map<string,CalculationPatch>();
 let next=p;const abort=()=>{client.cancel();legacy.cancel()},check=()=>{if(signal.aborted)throw new DOMException('Cancelled','AbortError')};signal.addEventListener('abort',abort,{once:true});
 try{
  check();for(const original of index.order){
   if(!chosen.has(original.id)||patches.has(original.id))continue;check();const c=next.calculations.find(c=>c.id===original.id)!;
   if(c.kind==='xrd-fit'){
    const outputs=next.calculations.filter(o=>o.kind==='xrd-output'&&o.parameters.masterCalculationId===c.id);
    try{
     const params=c.parameters as unknown as XrdParameters,result=await client.run(xrdRequest(next,`dataset:${c.sourceDatasetIds[0]}`,params));check();
     next=applyXrdFit(next,`dataset:${c.sourceDatasetIds[0]}`,params,result,String(c.parameters.resultName??'XRD'),c.id);
     for(const id of [c.id,...outputs.map(o=>o.id)]){const calculation=next.calculations.find(o=>o.id===id)!;patches.set(id,{calculation,datasetId:calculation.resultDatasetId??undefined,points:next.datasets.find(d=>d.id===calculation.resultDatasetId)?.points});}
    }catch(error){check();const code=error instanceof MathError?error.code:'XRD_CALCULATION_FAILED',ids=new Set([c.id,...outputs.map(o=>o.id)]);next={...next,calculations:next.calculations.map(o=>ids.has(o.id)?{...o,status:'invalid',summary:{...o.summary,errorCode:code}}:o)};for(const calculation of next.calculations.filter(o=>ids.has(o.id)))patches.set(calculation.id,{calculation});}
   }else if(c.kind!=='xrd-output'){
    if(c.sourceDatasetIds.some(did=>{const producer=next.calculations.find(o=>o.resultDatasetId===did);return producer&&producer.status!=='valid'})){const calculation={...c,status:'invalid' as const,summary:{...c.summary,errorCode:'MATH_DEPENDENCY_INVALID'}};next={...next,calculations:next.calculations.map(o=>o.id===c.id?calculation:o)};patches.set(c.id,{calculation});continue;}
    const response=await legacy.run({type:'recompute',project:next,targets:[c.id],exact:true});check();if(response.type==='recompute'){next=response.project;for(const patch of response.patches??[])patches.set(patch.calculation.id,patch);}
   }
  }
  check();return [...patches.values()];
 }finally{signal.removeEventListener('abort',abort);client.cancel();legacy.cancel();}
}
