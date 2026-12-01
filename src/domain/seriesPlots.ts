import type {Dataset,Point,ProjectDocument,Series,SeriesPlot} from './model';
import {schemaAtLeast} from './model';
import {setSeriesMode} from './seriesDisplay';
import {uncertaintyBounds} from './uncertainty';
import {histogramEdges} from './math/histogram';
export type PlotKind=Series['mode']|SeriesPlot['kind'];
export function plotKind(p:ProjectDocument,s:Series):PlotKind{return s.plot?.kind??((p.extensions.seriesInterpolation as Record<string,string>|undefined)?.[s.id]?.startsWith('step')?'step':s.mode)}
export function setPlotKind(p:ProjectDocument,sid:string,kind:PlotKind):ProjectDocument{
 const series=p.series.find(s=>s.id===sid);if(!series)return p;
 const interpolation={...(p.extensions.seriesInterpolation as Record<string,string>|undefined)};delete interpolation[sid];
 const base={...p,extensions:{...p.extensions,seriesInterpolation:interpolation}};
 if(['line','points','line-points'].includes(kind))return setSeriesMode({...base,series:base.series.map(s=>{if(s.id!==sid)return s;const{plot:_,...rest}=s;void _;return rest})},sid,kind as Series['mode']);
 return {...base,schemaVersion:schemaAtLeast(p.schemaVersion,'1.4.0'),series:p.series.map(s=>s.id===sid?{...s,mode:'line',style:{...s.style,markerVisible:false},plot:{...s.plot,kind:kind as SeriesPlot['kind']}}:s)};
}
const widths=new WeakMap<readonly Point[],number>();
export function autoBarWidth(points:readonly Point[]):number{
 const cached=widths.get(points);if(cached!==undefined)return cached;let gap=Infinity;
 for(let i=1;i<points.length;i++){const dx=Math.abs(points[i].x-points[i-1].x);if(dx>0&&Number.isFinite(dx))gap=Math.min(gap,dx)}
 const width=Number.isFinite(gap)?gap*.8:1;const result=width>0?width:Number.MIN_VALUE;widths.set(points,result);return result;
}
export function seriesBins(p:ProjectDocument,s:Series):number[]|undefined{
 if(s.plot?.kind!=='histogram')return;const c=p.calculations.find(c=>c.resultDatasetId===s.datasetId&&c.kind==='histogram');
 if(!c||c.status!=='valid')return;
 try{return histogramEdges(Number(c.summary.binMin),Number(c.summary.binMax),Number(c.summary.bins))}catch{return}
}
export function plottedBounds(p:ProjectDocument,d:Dataset,s:Series){
 const b=uncertaintyBounds(d,s),kind=s.plot?.kind,baseline=s.plot?.baseline??0;
 if(kind==='area'||kind==='stem')return{...b,minY:Math.min(b.minY,baseline),maxY:Math.max(b.maxY,baseline)};
 if(kind==='columns'||kind==='bars'||kind==='histogram'){
  const edges=seriesBins(p,s),half=(s.plot?.width??autoBarWidth(d.points))/2;
  const lo=edges?.[0]??Math.max(-Number.MAX_VALUE,b.minX-half),hi=edges?.at(-1)??Math.min(Number.MAX_VALUE,b.maxX+half),min=Math.min(b.minY,baseline),max=Math.max(b.maxY,baseline);
  return kind==='bars'?{minX:min,maxX:max,minY:lo,maxY:hi}:{minX:lo,maxX:hi,minY:min,maxY:max};
 }
 return b;
}
