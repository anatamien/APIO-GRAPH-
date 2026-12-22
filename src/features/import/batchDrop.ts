import {addPairs,createProject,type ProjectDocument} from '../../domain/model';
import {fitView} from '../../domain/geometry';
import type {DroppedFile} from '../../platform/files';
import {decodeText,parseText,type ParsedTable,type ParseOptions} from './parser';

export const isBatchText = (name:string) => /\.(txt|csv|tsv|xy)$/i.test(name);
const options:ParseOptions={delimiter:'auto',decimal:'auto',header:'auto',comments:true};
const palette=['#0072B2','#D55E00','#009E73','#CC79A7','#9D7400','#6058AA','#597900','#A84836','#007F89','#584353'];

async function parse(text:string,signal:AbortSignal):Promise<ParsedTable>{
 signal.throwIfAborted();
 if(text.length<=100000||typeof Worker==='undefined')return parseText(text,options);
 const worker=new Worker(new URL('./parse.worker.ts',import.meta.url),{type:'module'});
 let abort=()=>{};
 try{return await new Promise<ParsedTable>((resolve,reject)=>{
  abort=()=>reject(signal.reason);
  signal.addEventListener('abort',abort,{once:true});
  worker.onmessage=({data})=>data.table?resolve(data.table):reject(new Error('import.parseFailure'));
  worker.onerror=()=>reject(new Error('import.parseFailure'));
  worker.postMessage({text,options});
 });}finally{signal.removeEventListener('abort',abort);worker.terminate()}
}

export async function buildDroppedGraphs(files:readonly DroppedFile[],mode:'overlay'|'tabs',title:string,signal:AbortSignal){
 const graphs:ProjectDocument[]=[],failed:{name:string;reason:string;line?:number;column?:number}[]=[];
 let combined=createProject();
 const curveNames=new Set<string>();
 const nextSuffix=new Map<string,number>();
 let sharedHeaders:string[]|undefined;
 for(const entry of files){
  let line:number|undefined,column:number|undefined;
  signal.throwIfAborted();
  try{
   const file=await entry.read();
   if(!file)throw new Error('import.parseFailure');
   let text:string;
   try{text=decodeText(file.bytes)}catch(e){
    if(e instanceof Error&&e.message==='invalid_encoding')throw new Error('import.batchEncoding');
    throw e;
   }
   const table=await parse(text,signal);
   if(table.ambiguous)throw new Error('import.ambiguous');
   if(!table.rows.length&&!table.diagnostics.length)throw new Error('import.batchNoRows');
   if(!table.rows.length||table.rows.length>1_000_000)throw new Error('batchXY');
   const rowIssue=table.rows.find(r=>r.values[0]==null||r.values[1]==null);
   const formatLine=table.diagnostics.reduce((first,d)=>d.code==='column_count'||d.code.includes('quote')?Math.min(first,d.line):first,Infinity);
   const firstBadLine=Math.min(formatLine,rowIssue?.line??Infinity);
   if(Number.isFinite(firstBadLine)){
    line=firstBadLine;
    if(rowIssue&&rowIssue.line<formatLine)column=rowIssue.values[0]==null?1:2;
    throw new Error('batchXY');
   }
   const name=file.name.replace(/\.[^.]+$/,'')||file.name;
   const source=mode==='overlay'?combined:createProject();
   let curveName=name;
   if(mode==='overlay'&&curveNames.has(name)){
    let suffix=nextSuffix.get(name)??2;
    do{curveName=name+' ('+suffix++ +')'}while(curveNames.has(curveName));
    nextSuffix.set(name,suffix);
   }
   let next=addPairs(source,table.rows.map(r=>({x:r.values[0]!,y:r.values[1]!})),curveName,{kind:'import',displayName:file.name});
   const dataset=next.datasets.at(-1)!;
   next={...next,extensions:{...next.extensions,sourceRows:{...(next.extensions.sourceRows as Record<string,unknown>|undefined),[dataset.id]:Object.fromEntries(dataset.points.map((point,i)=>[point.id,table.rows[i].line]))}}};
   if(mode==='overlay'){
    const series=next.series.at(-1)!;
    series.style={...series.style,stroke:palette[series.order%palette.length],dash:(['solid','dash','dot','dash-dot'] as const)[Math.floor(series.order/palette.length)%4]};
    curveNames.add(curveName);
    combined=next;
    const labels=[table.headers[0]||'X',table.headers[1]||'Y'];
    sharedHeaders=sharedHeaders?.map((label,i)=>label.normalize()===labels[i].normalize()?label:['X','Y'][i])??labels;
   }else graphs.push(finish(next,name,table.headers));
  }catch(e){signal.throwIfAborted();failed.push({name:entry.name,reason:e instanceof Error?e.message:String(e),line,column})}
  // Give the UI a frame between files even when every file is small.
  await new Promise<void>(resolve=>setTimeout(resolve,0));
 }
 signal.throwIfAborted();
 if(mode==='overlay'&&combined.datasets.length)graphs.push(finish(combined,title,sharedHeaders??[]));
 return {graphs,failed};
}
const axisLabel=(value:string|undefined,fallback:string)=>value&&Array.from(value).length<=500?value:fallback;
function finish(graph:ProjectDocument,title:string,headers:string[]){
 return fitView({...graph,project:{...graph.project,title},axes:{x:{...graph.axes.x,label:axisLabel(headers[0],'X')},y:{...graph.axes.y,label:axisLabel(headers[1],'Y')}}});
}