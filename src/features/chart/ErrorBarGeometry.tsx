import {memo,useMemo} from 'react';
import type {Dataset,Series,Viewport} from '../../domain/model';
import type {Coordinates} from '../../domain/geometry';
import {defaultErrorBars,pointUncertainty,uncertaintyExtent} from '../../domain/uncertainty';
import {visibleMarkerPoints} from './displayPoints';
export const ErrorBarGeometry=memo(function ErrorBarGeometry({dataset:d,series:s,coordinates:c,view,screen,margin,budget,color}:{dataset:Dataset;series:Series;coordinates:Coordinates;view:Viewport;screen:boolean;margin:number;budget:number;color:string}){
 const horizontal=s.plot?.kind==='bars',st=defaultErrorBars(s),paths=useMemo(()=>{
  if(!st.x&&!st.y)return [];
  if(!d.uncertainty&&!s.uncertainty&&!s.errorBars){const extent=uncertaintyExtent(d.points);if(!extent.xCount&&!extent.yCount)return []}
  const points=screen?visibleMarkerPoints(d.points,horizontal?view.yMin:view.xMin,horizontal?view.yMax:view.xMax,budget,margin,horizontal?[view.xMin,view.xMax]:[view.yMin,view.yMax]):d.points,result:string[]=[];let path='',count=0;
  const cap=st.capSizePt*2/3,segment=(x1:number,y1:number,x2:number,y2:number)=>{if([x1,y1,x2,y2].every(Number.isFinite))path+=horizontal?`M${y1} ${x1}L${y2} ${x2}`:`M${x1} ${y1}L${x2} ${y2}`};
  for(const p of points){const x=horizontal?c.y(p.x):c.x(p.x),y=horizontal?c.x(p.y):c.y(p.y),dx=st.x?pointUncertainty(d,p,'x',s):undefined,dy=st.y?pointUncertainty(d,p,'y',s):undefined;
   if(dx&&dx>0){const a=horizontal?c.y(p.x-dx):c.x(p.x-dx),b=horizontal?c.y(p.x+dx):c.x(p.x+dx);segment(a,y,b,y);if(cap){segment(a,y-cap,a,y+cap);segment(b,y-cap,b,y+cap)}}
   if(dy&&dy>0){const a=horizontal?c.x(p.y-dy):c.y(p.y-dy),b=horizontal?c.x(p.y+dy):c.y(p.y+dy);segment(x,a,x,b);if(cap){segment(x-cap,a,x+cap,a);segment(x-cap,b,x+cap,b)}}
   if(++count%256===0&&path){result.push(path);path=''}
  }if(path)result.push(path);return result;
 },[horizontal,d.points,d.uncertainty,s.uncertainty,s.errorBars,st.x,st.y,st.capSizePt,c,view,screen,margin,budget]);
 if(!paths.length)return null;
 return <g data-error-bars={s.id} fill="none" stroke={color} strokeWidth={st.widthPt*4/3} pointerEvents="none">{paths.map((path,i)=><path key={i} d={path}/>)}</g>;
});
