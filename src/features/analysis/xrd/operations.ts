import {id,makeSeries,schemaAtLeast,type Calculation,type Point,type ProjectDocument} from '../../../domain/model';
import {MathError} from '../../../domain/math';
import {datasetUnits,dependencyIndex,dependentCalculations} from '../../../domain/dependencies';
import {addCalculation} from '../operations';
import {replaceCalculation} from '../recalculation';
import type {XrdData,XrdParameters,XrdRequest,XrdResult} from './types';
export function xrdRequest(p:ProjectDocument,sourceId:string,parameters:XrdParameters):Extract<XrdRequest,{action:'fit'}>{
 const index=dependencyIndex(p),dataset=index.datasets.get(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,''));
 if(!dataset)throw new MathError('MATH_SOURCE_MISSING');if(index.producers.get(dataset.id)&&index.producers.get(dataset.id)?.status!=='valid')throw new MathError('MATH_DEPENDENCY_INVALID');
 if(dataset.points.length<40||dataset.points.length>200000)throw new MathError('XRD_POINTS');
 const x=dataset.points.map(p=>p.x),y=dataset.points.map(p=>p.y);
 const uncertainty=dataset.uncertainty?.y;
 const weights=parameters.weightMode==='uncertainty'?dataset.points.map(p=>{const sigma=uncertainty?.mode==='none'?undefined:uncertainty?.mode==='constant'?uncertainty.value:p.errorY;const weight=sigma===undefined?NaN:1/(sigma*sigma);if(sigma===undefined||sigma<=0||!Number.isFinite(weight)||weight<=0)throw new Error('XRD_WEIGHTS');return weight}):null;
 return{action:'fit',request:{x,y,weights,phases:parameters.phases,settings:parameters.settings}};
}
export function xrdData(r:XrdResult):XrdData{return{version:1,engine_version:r.engine_version,phases:r.phases,rwp_pct:r.rwp_pct,zero_shift_deg:r.zero_shift_deg,notes:r.notes,composition_sensitive:r.composition_sensitive,background_diagnostics:r.background_diagnostics,elapsed_ms:r.elapsed_ms,wpd:r.wpd?.summary??null}}
export function applyXrdFit(p:ProjectDocument,sourceId:string,parameters:XrdParameters,r:XrdResult,name:string,editingId?:string):ProjectDocument{
 if(!r.x.length||r.x.length!==r.calculated.length||r.x.length!==r.observed.length)throw new Error('XRD_INVALID_RESPONSE');
 const data=xrdData(r),result={points:Array.from(r.x,(x,i)=>({x,y:r.calculated[i]})),summary:{n:r.x.length,rwp:r.rwp_pct,wpdRwp:r.wpd?.summary.rwp_pct??null,phaseCount:r.phases.length},data:{xrd:data}};
 const previous=editingId?p.calculations.find(c=>c.id===editingId&&c.kind==='xrd-fit'):undefined;if(editingId&&!previous)throw new Error('XRD_MASTER_MISSING');
 let next=previous?replaceCalculation(p,previous.id,parameters as unknown as Record<string,unknown>,result,name):addCalculation(p,sourceId,'xrd-fit',parameters as unknown as Record<string,unknown>,result,name);
 const master=previous?next.calculations.find(c=>c.id===previous.id)!:next.calculations.at(-1)!,oldOutputs=p.calculations.filter(c=>c.kind==='xrd-output'&&c.parameters.masterCalculationId===master.id),used=new Set<string>();
 const outputs=[{key:'background',name:'Background',values:r.background},{key:'residual',name:'Residual',values:r.residual},...r.contributions.map(c=>({key:`phase:${c.phase_id}`,name:c.name,values:c.values})),...(r.wpd?[{key:'wpd',name:'WPD',values:r.wpd.profile},{key:'wpd-residual',name:'WPD residual',values:r.wpd.residual}]:[])];
 for(const [at,output] of outputs.entries()){
  if(output.values.length!==r.x.length)throw new Error('XRD_INVALID_RESPONSE');
  const old=oldOutputs.find(c=>c.parameters.output===output.key),cid=old?.id??id(),did=old?.resultDatasetId??id(),before=next.datasets.find(d=>d.id===did),byX=new Map(before?.points.map(p=>[p.x,p.id]));
  const points:Point[]=Array.from(r.x,(x,i)=>({id:byX.get(x)??id(),x,y:output.values[i]}));
  if(before){const surviving=new Set(points.map(p=>p.id));if([...p.objects.flatMap(o=>o.anchors),p.legend.anchor].some(a=>a.mode==='point'&&a.datasetId===did&&!surviving.has(a.pointId)))throw new MathError('MATH_ANCHORED_RESULT_SHAPE');}
  const calculation:Calculation={id:cid,kind:'xrd-output',sourceDatasetIds:[master.resultDatasetId!,master.sourceDatasetIds[0]],resultDatasetId:did,parameters:{masterCalculationId:master.id,output:output.key,resultName:old?.parameters.resultName??`${name} · ${output.name}`,sourceUnits:datasetUnits(p,master.sourceDatasetIds[0]),calculatedAt:new Date().toISOString()},algorithmVersion:1,status:'valid',summary:{n:points.length}};
  used.add(cid);
  if(old){next={...next,calculations:next.calculations.map(c=>c.id===cid?calculation:c),datasets:next.datasets.map(d=>d.id===did?{...d,points}:d)}}
  else{const series=makeSeries(did,String(calculation.parameters.resultName),next.series.length),colors=['#777D58','#A04E57','#476E98','#687E58','#967A42','#887197','#3F8D92','#B36544'];series.style.stroke=colors[at%colors.length];series.style.dash=output.key==='background'?'dash':'solid';series.visible=!output.key.includes('residual')&&!output.key.startsWith('phase:');next={...next,calculations:[...next.calculations,calculation],datasets:[...next.datasets,{id:did,name:series.name,role:'derived',source:{kind:'calculation',calculationId:cid},points}],series:[...next.series,series]};}
 }
 const removed=oldOutputs.filter(c=>!used.has(c.id)),removedDatasets=new Set(removed.map(c=>c.resultDatasetId)),index=dependencyIndex(p);
 for(const c of removed)if(c.resultDatasetId&&(dependentCalculations(index,[c.resultDatasetId]).size||[...p.objects.flatMap(o=>o.anchors),p.legend.anchor].some(a=>a.mode==='point'&&a.datasetId===c.resultDatasetId)))throw new MathError('PEAK_FIT_OUTPUT_IN_USE');
 if(removed.length){const ids=new Set(removed.map(c=>c.id));next={...next,calculations:next.calculations.filter(c=>!ids.has(c.id)),datasets:next.datasets.filter(d=>!removedDatasets.has(d.id)),series:next.series.filter(s=>!removedDatasets.has(s.datasetId))};}
 if(!previous)next={...next,series:next.series.map(s=>s.datasetId===master.resultDatasetId?{...s,style:{...s.style,stroke:'#A04E57',markerStroke:'#A04E57'}}:s)};
 return{...next,schemaVersion:schemaAtLeast(next.schemaVersion,'1.5.0')};
}
