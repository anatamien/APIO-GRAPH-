import type {Page} from '@playwright/test';
import {xrdFixture} from './xrd';
import {refinedXrdFixture} from './xrdRefinement';
import type {XrdRequest} from '../../src/features/analysis/xrd/types';
/** UI transport fixture only. Rust numerical validation uses real processes. */
export async function installXrdBridge(page:Page){
 const fixture=xrdFixture();
 await page.evaluate(({result,refinement})=>{
  const state={gate:false,cancelled:0,saved:[] as number[],requests:[] as XrdRequest[],result:result as unknown,error:''};
  const transfers=new Map<number,number[]>();let transferId=0;
  Object.assign(window,{isTauri:true,xrdTest:state,__TAURI_INTERNALS__:{metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>0,unregisterCallback:()=>{},invoke:async(command:string,args:unknown,options?:{headers?:Record<string,string>})=>{
   const a=args as {requestId:string;request:XrdRequest};
   if(command==='xrd_start'){
    const request=structuredClone(a.request);
    if(request.action==='fit'){const q=request.request;q.x=q.x.map(Number);q.y=q.y.map(Number);q.weights=q.weights?.map(Number)??null;q.settings.min_angle=Number(q.settings.min_angle);q.settings.max_angle=Number(q.settings.max_angle);if(q.settings.excluded_ranges)q.settings.excluded_ranges=q.settings.excluded_ranges.map(([a,b])=>[Number(a),Number(b)]);}
    state.requests.push(request);
    if(request.action==='fit'){
     const q=request.request,r=structuredClone(result),positions=q.x.map((x,i)=>({x,i})).filter(p=>p.x>=q.settings.min_angle&&p.x<=q.settings.max_angle),values=(source:number[])=>positions.map(p=>source[p.i]);
     r.x=positions.map(p=>p.x);r.observed=values(q.y);r.calculated=r.observed.map(y=>y-.1);r.background=r.x.map(()=>50);r.residual=r.x.map(()=>.1);r.weights=r.observed.map(y=>1/Math.max(y,1));r.contributions=[{phase_id:q.phases[0].id,name:q.phases[0].name,values:r.observed.map(y=>y-50)}];r.phases[0].name=q.phases[0].name;r.phases[0].cif=q.phases[0].id+'.cif';if(!q.settings.wpd)r.wpd=null;else if(r.wpd){r.wpd.profile=r.observed.slice();r.wpd.background=r.background.slice();r.wpd.residual=r.x.map(()=>0)}
     if(q.refinement){
      r.engine_version='apio-xrd-2';r.refinement=structuredClone(refinement);
      r.refinement!.parameters=r.refinement!.parameters.map(p=>{const id=p.id.replace('phase/reference/',`phase/${q.phases[0].id}/`),override=q.refinement!.overrides.find(o=>o.id===id),refine=override?.refine??true;return{...p,id,value:override?.value??p.value,refine,state:refine?'refined':'fixed'}});
      r.refinement!.independent_ids=r.refinement!.parameters.filter(p=>p.state==='refined').map(p=>p.id);const n=r.refinement!.independent_ids.length;r.refinement!.rank=n;r.refinement!.correlations=Array.from({length:n},(_,i)=>Array.from({length:n},(_,j)=>i===j?1:0));
     }
     if(q.settings.excluded_ranges?.length){
      r.engine_version='apio-xrd-3';r.refinement!.warm_start='masked-pattern-search-v1';
      const ranges=structuredClone(q.settings.excluded_ranges),excluded=(x:number)=>ranges.some(([a,b])=>x>=a&&x<=b),excluded_count=r.x.filter(excluded).length;
      r.weights=r.weights.map((w,i)=>excluded(r.x[i])?0:w);r.exclusions={ranges,included_count:r.x.length-excluded_count,excluded_count};
     }if(q.settings.profile_model==='voigt'){r.engine_version='apio-xrd-4';r.refinement!.warm_start='voigt-pattern-search-v1'}state.result=r;
    }else if(a.request.action==='parameters'){
     state.result=[...a.request.phases.flatMap(phase=>refinement!.parameters.filter(p=>p.id.startsWith('phase/')).map(({state:_state,at_bound:_bound,...p})=>({...p,id:p.id.replace('phase/reference/',`phase/${phase.id}/`),refine:true}))),...refinement!.parameters.filter(p=>p.id==='global/zero').map(({state:_state,at_bound:_bound,...p})=>({...p,refine:true}))];
    }else state.result=[{bank:0,x:result.x,y:result.observed,weights:result.weights,radiation:{wavelengths_a:[1.5406],relative_intensity:[1],source:'synthetic import fixture'},meta:{}}];
    return null;
   }
   if(command==='xrd_poll')return{status:state.error?'error':state.gate?'running':'done',stage:'fit',error:state.error||null};
   if(command==='xrd_result')return new TextEncoder().encode(JSON.stringify(state.result)).buffer;
   if(command==='xrd_cancel'){state.cancelled++;return null;}
   if(command==='begin_binary_transfer'){transfers.set(++transferId,[]);return transferId;}
   if(command==='append_binary_transfer'){const bytes=transfers.get(Number(options?.headers?.['x-apio-transfer']));if(!bytes||bytes.length!==Number(options?.headers?.['x-apio-offset']))throw new Error('test transfer offset');for(const byte of args as Uint8Array)bytes.push(byte);return bytes.length;}
   if(command==='abort_binary_transfer'){transfers.delete((args as {id:number}).id);return;}
   if(command==='save_project'||command==='save_image'){state.saved=options?.headers?.['x-apio-transfer']?transfers.get(Number(options.headers['x-apio-transfer']))!:Array.from(args as Uint8Array);return 'Synthetic.aph';}
   return null;
  }}});
 },{result:fixture.result,refinement:refinedXrdFixture().result.refinement});
}
