import {invoke,isTauri} from '@tauri-apps/api/core';
import type {ImportedXrdScan,XrdRequest,XrdResult} from './types';
export const nativeXrdAvailable=()=>isTauri();
type Active={id:string;controller:AbortController;worker?:Worker};
export class XrdClient {
 private active?:Active;
 async run(request:Extract<XrdRequest,{action:'fit'}>,progress?:(stage:string)=>void):Promise<XrdResult>;
 async run(request:Extract<XrdRequest,{action:'read'}>,progress?:(stage:string)=>void):Promise<ImportedXrdScan[]>;
 async run(request:XrdRequest,progress?:(stage:string)=>void):Promise<XrdResult|ImportedXrdScan[]>{
  this.cancel();if(!nativeXrdAvailable())throw new Error('XRD_NATIVE_REQUIRED');
  const active:Active={id:crypto.randomUUID(),controller:new AbortController()};this.active=active;
  const signal=active.controller.signal,check=()=>{if(signal.aborted)throw new DOMException('Cancelled','AbortError')};
  const wait=()=>new Promise<void>((resolve,reject)=>{const abort=()=>{clearTimeout(timer);reject(new DOMException('Cancelled','AbortError'))};const timer=setTimeout(()=>{signal.removeEventListener('abort',abort);resolve()},200);signal.addEventListener('abort',abort,{once:true});if(signal.aborted)abort()});
  try{
   await invoke('xrd_start',{requestId:active.id,request});check();
   for(;;){
    check();const state=await invoke<{status:string;stage:string;error:string|null}>('xrd_poll',{requestId:active.id});check();
    progress?.(state.stage);if(state.status==='error')throw new Error(state.error??'XRD_WORKER_FAILED');
    if(state.status==='done')break;await wait();
   }
   const raw=await invoke<ArrayBuffer|number[]>('xrd_result',{requestId:active.id});check();
   const bytes=raw instanceof ArrayBuffer?raw:Uint8Array.from(raw).buffer;
   return await new Promise<XrdResult|ImportedXrdScan[]>((resolve,reject)=>{
    const worker=new Worker(new URL('./decode.worker.ts',import.meta.url),{type:'module'});active.worker=worker;
    const abort=()=>{worker.terminate();reject(new DOMException('Cancelled','AbortError'))};signal.addEventListener('abort',abort,{once:true});
    worker.onmessage=({data}:{data:{result:XrdResult|ImportedXrdScan[];error?:string}})=>{signal.removeEventListener('abort',abort);worker.terminate();if(data.error)reject(new Error(data.error));else resolve(data.result)};
    worker.onerror=()=>{signal.removeEventListener('abort',abort);worker.terminate();reject(new Error('XRD_INVALID_RESPONSE'))};
    worker.postMessage({bytes,fit:request.action==='fit'},[bytes]);if(signal.aborted)abort();
   });
  }finally{active.worker?.terminate();await invoke('xrd_cancel',{requestId:active.id}).catch(()=>{});if(this.active===active)this.active=undefined;}
 }
 cancel(){const active=this.active;if(!active)return;this.active=undefined;active.controller.abort();active.worker?.terminate();void invoke('xrd_cancel',{requestId:active.id}).catch(()=>{});}
}
