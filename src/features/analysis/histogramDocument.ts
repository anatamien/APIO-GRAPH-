import type {ProjectDocument} from '../../domain/model';
import {id} from '../../domain/model';
import {datasetUnits,dependencyIndex} from '../../domain/dependencies';
import {fitContent} from '../../domain/fitContent';
import type {CalculationResult} from '../../domain/math';
import {addCalculation} from './operations';
/** An independent tab retains immutable source IDs and the dependency graph.
 * It shares the source arrays in memory, never replaces them with bin counts. */
export function histogramDocument(p:ProjectDocument,sourceId:string,parameters:Record<string,unknown>,result:CalculationResult,name:string,labels:{x:string;y:string}):ProjectDocument{
 const next=addCalculation(p,sourceId,'histogram',parameters,result,name),series=next.series.at(-1)!,dataset=next.datasets.at(-1)!,source=p.datasets.find(d=>d.id===(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,'')))!;
 const index=dependencyIndex(next),needed=new Set<string>(),calculations=new Set<string>(),visit=(id:string)=>{if(needed.has(id))return;needed.add(id);const c=index.producers.get(id);if(c){calculations.add(c.id);c.sourceDatasetIds.forEach(visit)}};visit(dataset.id);
 const unit=datasetUnits(p,source.id)[parameters.field==='x'?'x':'y'],date=new Date().toISOString();
 const graph:ProjectDocument={...next,project:{...next.project,id:id(),title:name,createdAt:date,updatedAt:date},objects:[],editor:{...next.editor,selectedObjectId:null},series:next.series.map(s=>({...s,visible:s.id===series.id})),axes:{x:{...p.axes.x,label:labels.x,unit,mode:'auto',tickMode:'auto'},y:{...p.axes.y,label:labels.y,unit:parameters.normalization==='density'&&unit?`1/(${unit})`:'',mode:'auto',tickMode:'auto'}},legend:{...next.legend,visible:false,anchor:{mode:'page',pageX:.08,pageY:.015}},extensions:{...next.extensions,documentMode:undefined,sheetViewport:undefined,plotAreas:undefined,plotFrame:undefined,axisDisplay:undefined,legendStyle:undefined,datasetUnits:{...Object.fromEntries(p.datasets.map(d=>[d.id,datasetUnits(p,d.id)])),[dataset.id]:{x:unit,y:parameters.normalization==='density'&&unit?`1/(${unit})`:''}}}};
 const retained={...graph,datasets:graph.datasets.filter(d=>needed.has(d.id)),calculations:graph.calculations.filter(c=>calculations.has(c.id)),series:graph.series.filter(s=>needed.has(s.datasetId))};
 return {...retained,viewport:fitContent(retained,retained.page.widthPx,retained.page.heightPx)};
}
