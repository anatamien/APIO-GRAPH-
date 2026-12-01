import type {Page} from '@playwright/test';
import {xrdFixture} from './xrd';
import type {XrdRequest} from '../../src/features/analysis/xrd/types';
/** UI transport fixture only. Rust numerical validation uses real processes. */
export async function installXrdBridge(page:Page){
 const fixture=xrdFixture();
 await page.evaluate(({result})=>{
  const state={gate:false,cancelled:0,saved:[] as number[],requests:[] as XrdRequest[],result:result as unknown,error:''};
  Object.assign(window,{isTauri:true,xrdTest:state,__TAURI_INTERNALS__:{metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>0,unregisterCallback:()=>{},invoke:async(command:string,args:unknown)=>{
   const a=args as {requestId:string;request:XrdRequest};
   if(command==='xrd_start'){
    state.requests.push(a.request);
    if(a.request.action==='fit'){
     const q=a.request.request,r=structuredClone(result),positions=q.x.map((x,i)=>({x,i})).filter(p=>p.x>=q.settings.min_angle&&p.x<=q.settings.max_angle),values=(source:number[])=>positions.map(p=>source[p.i]);
     r.x=positions.map(p=>p.x);r.observed=values(q.y);r.calculated=r.observed.map(y=>y-.1);r.background=r.x.map(()=>50);r.residual=r.x.map(()=>.1);r.weights=r.observed.map(y=>1/Math.max(y,1));r.contributions=[{phase_id:q.phases[0].id,name:q.phases[0].name,values:r.observed.map(y=>y-50)}];r.phases[0].name=q.phases[0].name;r.phases[0].cif=q.phases[0].id+'.cif';if(!q.settings.wpd)r.wpd=null;else if(r.wpd){r.wpd.profile=r.observed.slice();r.wpd.background=r.background.slice();r.wpd.residual=r.x.map(()=>0)}state.result=r;
    }else state.result=[{bank:0,x:result.x,y:result.observed,weights:result.weights,radiation:{wavelengths_a:[1.5406],relative_intensity:[1],source:'synthetic import fixture'},meta:{}}];
    return null;
   }
   if(command==='xrd_poll')return{status:state.error?'error':state.gate?'running':'done',stage:'fit',error:state.error||null};
   if(command==='xrd_result')return new TextEncoder().encode(JSON.stringify(state.result)).buffer;
   if(command==='xrd_cancel'){state.cancelled++;return null;}
   if(command==='save_project'||command==='save_image'){state.saved=Array.from(args as Uint8Array);return 'Synthetic.aph';}
   return null;
  }}});
 },{result:fixture.result});
}
