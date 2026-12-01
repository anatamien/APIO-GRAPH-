import {memo,useMemo} from 'react';
import type {Dataset,Series,Viewport} from '../../domain/model';
import type {Coordinates} from '../../domain/geometry';
import {autoBarWidth} from '../../domain/seriesPlots';
import {plotPaths} from './plotPaths';
import {ErrorBarGeometry} from './ErrorBarGeometry';
import {outputColor,outputStyle,dashArray,type ColorMode} from './ChartScene';
export const PlotTrace=memo(function PlotTrace({s,dataset:d,c,view,mode,screen,margin,budget,index,edges,breakIds,interpolation}:{s:Series;dataset:Dataset;c:Coordinates;view:Viewport;mode:ColorMode;screen:boolean;margin:number;budget:number;index:number;edges?:number[];breakIds?:string[];interpolation?:string}){
 const plot=s.plot!,style=outputStyle(s,index,mode),width=plot.width??autoBarWidth(d.points);
 const paths=useMemo(()=>plotPaths(d.points,plot,c,view,screen,margin,budget,width,edges,breakIds,interpolation),[d.points,plot,c,view,screen,margin,budget,width,edges,breakIds,interpolation]);
 const fill=plot.kind==='stem'?'none':mode==='strict-bw'?'url(#hatch)':outputColor(plot.fill??s.style.stroke,mode);
 return <g data-series={s.id} data-target={`series:${s.id}`} data-plot-kind={plot.kind} opacity={style.opacity}>
  {paths.map((path,i)=><path key={i} data-plot-path={plot.kind} d={path} fill={fill} fillOpacity={mode==='strict-bw'?1:plot.fillOpacity??(plot.kind==='area'?.25:.7)} stroke={style.stroke} strokeWidth={style.strokeWidthPt*4/3} strokeDasharray={dashArray[style.dash]} pointerEvents={screen?'all':undefined}/>)}
  <ErrorBarGeometry dataset={d} series={s} coordinates={c} view={view} screen={screen} margin={margin} budget={budget} color={outputColor(s.errorBars?.color??s.style.stroke,mode)}/>
 </g>;
});
