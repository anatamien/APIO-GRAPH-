import type {XrdResult} from './types';
const scope=self as unknown as {onmessage:((event:{data:{bytes:ArrayBuffer;fit:boolean}})=>void)|null;postMessage:(data:unknown,transfer?:Transferable[])=>void};
scope.onmessage=({data}:{data:{bytes:ArrayBuffer;fit:boolean}})=>{
 try{
  const result=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(data.bytes)) as XrdResult;
  const transfer:ArrayBuffer[]=[];
  if(data.fit){
   const pack=(values:number[]|Float64Array)=>{const a=Float64Array.from(values);transfer.push(a.buffer);return a};
   for(const key of ['x','observed','calculated','background','residual','weights'] as const)result[key]=pack(result[key]);
   result.contributions.forEach(c=>c.values=pack(c.values));
   if(result.wpd)for(const key of ['profile','background','residual'] as const)result.wpd[key]=pack(result.wpd[key]);
  }
  scope.postMessage({result},transfer);
 }catch{scope.postMessage({error:'XRD_INVALID_RESPONSE'})}
};
