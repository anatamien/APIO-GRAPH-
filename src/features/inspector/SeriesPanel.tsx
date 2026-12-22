import './chartPanelLayout.css';
import {dashArray} from '../chart/ChartScene';
import {PlotTypeEditor} from './PlotTypeEditor';
import {ScientificStyleEditor} from './ScientificStyleEditor';
import {UncertaintyEditor} from './UncertaintyEditor';
import {Fragment,useEffect} from 'react';
import {Shapes} from 'lucide-react';
import {Panel,Field,NumberField,Check,Select,SegmentControl,type T} from '../../app/controls';
import type {ProjectDocument,Series,Dash,Marker} from '../../domain/model';
import {effectiveMarkers,setSeriesMode,setSeriesPoints} from '../../domain/seriesDisplay';
import {ColorPicker} from './ColorPicker';
import {addTranslations} from '../../app/i18n';
import {removeDataNode} from '../../domain/dependencies';
import './seriesLineStyle.css';
addTranslations({seriesLineStyle:['Тип линии','Line style'],seriesSolidAction:['Сделать сплошной','Make solid'],seriesPatternHint:['Это узор линии, а не маркеры точек.','This is a line pattern, not point markers.']});
addTranslations({graphProperties:['Свойства графика','Graph properties'],currentSeries:['Текущая серия','Current series'],displayGroup:['Отображение','Display'],lineGroup:['Линия','Line'],markerGroup:['Маркеры','Markers'],advancedGroup:['Дополнительные свойства','Advanced properties'],modeLine:['Линия','Line'],modePoints:['Точки','Points'],modeBoth:['Оба','Both'],showPoints:['Показывать точки','Show points']});
addTranslations({seriesLineStyle:['Тип линии','Line style']});
addTranslations({uiSourceDetails:['Сведения об источнике','Source details']});
addTranslations({chooseSeries:['Выберите серию','Choose a series'],seriesUnavailable:['Результат недоступен:','Result unavailable:'],seriesOutdated:['нужен перерасчёт','recalculation required'],seriesInvalid:['ошибка расчёта','calculation error'],seriesColorHint:['Контур в цвет линии меняется вместе с ней. Другой цвет контура сохраняется.','Matching marker outlines follow the line color. Custom outlines stay unchanged.']});
function seriesChoices(series:Series[],t:T):[string,string][]{
 const counts=new Map<string,number>();
 const next=new Map<string,number>();
 const used=new Set<string>();
 const display=(s:Series,name:string)=>s.visible?name:name+' \u00b7 '+t('hiddenSeries');
 for(const s of series){
  counts.set(s.name,(counts.get(s.name)??0)+1);
  used.add(display(s,s.name));
 }
 return series.map(s=>{
  if(counts.get(s.name)===1)return [s.id,display(s,s.name)];
  let index=next.get(s.name)??1,label:string;
  do{label=display(s,s.name+' ('+(index++)+')')}while(used.has(label));
  next.set(s.name,index);used.add(label);
  return [s.id,label];
 });
}
export function SeriesPanel({project:p,t,onSelect,onClose,onChange,selectedId,onObjects,onDataResults,onHistogram}:{project:ProjectDocument;t:T;onSelect:(id:string)=>void;onClose:()=>void;onChange:(label:string,fn:(p:ProjectDocument)=>ProjectDocument)=>void;selectedId?:string;onObjects?:()=>void;onDataResults?:()=>void;onHistogram?:(source:string,calculationId?:string)=>void}){
 const s=p.series.find(s=>s.id===selectedId);
 useEffect(()=>{if(selectedId===undefined&&p.series[0])onSelect(p.series[0].id)},[selectedId,p.series,onSelect]);
 const update=(patch:Partial<Series>)=>{if(s)onChange('SetSeriesStyle',q=>({...q,series:q.series.map(a=>a.id===s.id?{...a,...patch}:a)}))};
 const markers=!!s&&effectiveMarkers(p,s);
 const calculation=p.calculations.find(calc=>calc.resultDatasetId===s?.datasetId);
 return <Panel keepDockOnCollapse title={t('graphProperties')} className="inspector graph-properties" t={t} onClose={onClose}>
  {onDataResults&&<button className="object-list-button" onClick={onDataResults}>{t('data.results')}</button>}
  {onObjects&&<button className="object-list-button" aria-label={t('graphObjects')} onClick={onObjects} title={t('graphObjects')}><Shapes size={17}/>{t('graphObjects')} ({p.objects.length})</button>}
  {p.series.length>0&&<Select label={t('currentSeries')} value={s?.id??''} items={[...(!s?[["",t('chooseSeries')] as [string,string]]:[]),...seriesChoices(p.series,t)]} onChange={onSelect}/>}
  <ScientificStyleEditor project={p} series={s} onChange={onChange} t={t}/>
  {s?<>
   <details className="source-metadata"><summary>{t('uiSourceDetails')}</summary><small title={s.id}>ID · {s.id}</small></details>
   {calculation&&calculation.status!=='valid'&&<p role="status" className="notice">{t('seriesUnavailable')} {t(calculation.status==='outdated'?'seriesOutdated':'seriesInvalid')}{typeof calculation.summary.errorCode==='string'?` · ${calculation.summary.errorCode}`:''}</p>}
   <Fragment key={s.id}>
   <section className="control-section"><h3>{t('displayGroup')}</h3><PlotTypeEditor project={p} series={s} t={t} onChange={onChange} onHistogram={()=>onHistogram?.(s.id,calculation?.kind==='histogram'?calculation.id:undefined)}/>
    {(!s.plot||s.plot.kind==='step')&&<Check label={t('showPoints')} value={markers} onChange={show=>onChange('PointMarkers',q=>setSeriesPoints(q,s.id,show))}/>}
    <Check label={t('showLegend')} value={p.legend.visible} onChange={visible=>onChange('Legend',q=>({...q,legend:{...q.legend,visible}}))}/>
    {!s.plot&&<SegmentControl label={t('mode')} value={markers?s.mode:'line'} items={[["line",t('modeLine')],["points",t('modePoints')],["line-points",t('modeBoth')]]} onChange={mode=>onChange('SetSeriesStyle',q=>setSeriesMode(q,s.id,mode as Series['mode']))}/>}
    <Check label={t('visible')} value={s.visible} onChange={visible=>update({visible})}/>
   </section>
   <section className="control-section"><h3>{t('lineGroup')}</h3>
    <ColorPicker label={t('color')} value={s.style.stroke} onChange={stroke=>update({style:{...s.style,stroke,markerStroke:s.style.markerStroke.toLowerCase()===s.style.stroke.toLowerCase()?stroke:s.style.markerStroke}})} t={t}/>
    {markers&&<small className="muted">{t('seriesColorHint')}</small>}
    <div className="row"><NumberField label={t('strokeWidth')} value={s.style.strokeWidthPt} min={0.5} max={12} onChange={strokeWidthPt=>update({style:{...s.style,strokeWidthPt}})}/>
    <div className="series-stroke-control"><Select label={t('seriesLineStyle')} value={s.style.dash} items={['solid','dash','dot','dash-dot'].map(a=>[a,t(a==='dash'?'dashLine':a)])} onChange={dash=>update({style:{...s.style,dash:dash as Dash}})}/><svg className="series-stroke-sample" width="32" height="12" viewBox="0 0 32 12" aria-hidden="true"><line x1="1" x2="31" y1="6" y2="6" stroke="currentColor" strokeWidth="2" strokeDasharray={dashArray[s.style.dash]}/></svg></div></div>
    {!s.plot&&(s.mode!=='points'||!markers)&&s.style.dash!=='solid'&&<div className="series-line-pattern"><p>{t('seriesPatternHint')}</p><button type="button" onClick={()=>update({style:{...s.style,dash:'solid'}})}>{t('seriesSolidAction')}</button></div>}
    <NumberField label={t('opacity')+', %'} value={s.style.opacity*100} min={0} max={100} onChange={opacity=>update({style:{...s.style,opacity:opacity/100}})}/>
   </section>
   {p.datasets.find(d=>d.id===s.datasetId)&&<UncertaintyEditor project={p} dataset={p.datasets.find(d=>d.id===s.datasetId)!} series={s} onChange={onChange} t={t}/>}
   {(!s.plot||s.plot.kind==='step')&&<details className="control-section marker-settings" open={markers||undefined} key={s.id+':'+markers}><summary>{t('markerGroup')}</summary>
    <Select label={t('markerShape')} value={s.style.markerShape} items={['circle','square','triangle','diamond','cross','plus'].map(a=>[a,t(a)])} onChange={markerShape=>update({style:{...s.style,markerShape:markerShape as Marker}})}/>
    <NumberField label={t('markerSize')} value={s.style.markerSizePt} min={0} max={32} onChange={markerSizePt=>update({style:{...s.style,markerSizePt}})}/>
    <ColorPicker label={t('markerFill')} value={s.style.markerFill} t={t} onChange={markerFill=>update({style:{...s.style,markerFill}})}/>
    <ColorPicker label={t('markerStroke')} value={s.style.markerStroke} t={t} onChange={markerStroke=>update({style:{...s.style,markerStroke}})}/>
   </details>}
   <section className="control-section"><h3>{t('advancedGroup')}</h3>
    <Field label={t('name')}><input aria-label={t('name')} value={s.name} onChange={e=>update({name:e.target.value})}/></Field>
    <Check label={t('includeAuto')} value={s.includeInAutoRange} onChange={includeInAutoRange=>update({includeInAutoRange})}/>
    <NumberField label={t('order')} value={s.order} min={0} step={1} onChange={order=>update({order:Math.floor(order)})}/>
    <button className="danger" onClick={()=>onChange('RemoveSeries',q=>removeDataNode(q,`series:${s.id}`,true))}>{t('delete')}</button>
   </section>
   </Fragment>
  </>:<p className="muted">{t('emptyHint')}</p>}
 </Panel>;
}
