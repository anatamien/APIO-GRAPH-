import {area,curveLinear,curveBasis,curveNatural,curveStep,curveStepBefore,curveStepAfter} from 'd3-shape';
import type {Point,SeriesPlot,Viewport} from '../../domain/model';
import type {Coordinates} from '../../domain/geometry';
import {visiblePoints} from './displayPoints';
import {traceGaps} from './traceGaps';
export function plotPaths(all:Point[],plot:SeriesPlot,c:Coordinates,view:Viewport,screen:boolean,margin:number,budget:number,width:number,edges?:number[],breaks?:string[],interpolation?:string):string[]{
 const horizontal=plot.kind==='bars',points=screen&&plot.kind!=='histogram'?visiblePoints(all,horizontal?view.yMin:view.xMin,horizontal?view.yMax:view.xMax,budget,margin):all,baseline=plot.baseline??0;
 if(plot.kind==='area'){
  const pixels=points.map(p=>({x:c.x(p.x),y:c.y(p.y)})),trace=traceGaps(all,points,pixels,breaks);
  const curve=({basis:curveBasis,natural:curveNatural,step:curveStep,'step-before':curveStepBefore,'step-after':curveStepAfter} as Record<string,typeof curveLinear>)[interpolation??'']??curveLinear;
  return[area<{x:number;y:number}>().defined(p=>Number.isFinite(p.x)&&Number.isFinite(p.y)).x(p=>p.x).y0(c.y(baseline)).y1(p=>p.y).curve(curve).digits(8)(trace)??''];
 }
 const paths:string[]=[];let path='',count=0;
 for(let i=0;i<points.length;i++){
  const p=points[i],left=edges?edges[i]:p.x-width/2,right=edges?edges[i+1]:p.x+width/2;
  if(plot.kind==='stem'){const x=c.x(p.x),a=c.y(baseline),b=c.y(p.y);if([x,a,b].every(Number.isFinite))path+=`M${x} ${a}V${b}`}
  else{const x0=horizontal?c.x(baseline):c.x(left),y0=horizontal?c.y(right):c.y(baseline);let x1=horizontal?c.x(p.y):c.x(right),y1=horizontal?c.y(left):c.y(p.y);
   if(screen){if(horizontal&&Math.abs(y1-y0)<1)y1=y0+Math.sign(y1-y0||1);if(!horizontal&&Math.abs(x1-x0)<1)x1=x0+Math.sign(x1-x0||1)}
   if([x0,x1,y0,y1].every(Number.isFinite))path+=`M${x0} ${y0}H${x1}V${y1}H${x0}Z`;
  }
  if(++count%512===0){paths.push(path);path=''}
 }
 if(path)paths.push(path);return paths;
}
