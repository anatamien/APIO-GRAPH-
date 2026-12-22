import {useEffect,useId,useMemo,useRef,useState} from 'react';
import type {ProjectDocument,CalculationKind} from '../../domain/model';
import {MathError,type CalculationResult} from '../../domain/math';
import {dependencyIndex} from '../../domain/dependencies';
import {Panel,Select,SegmentControl,NumberField,Field,ParameterGroup,ContextHelp} from '../../app/controls';
import {OperationSelect,OperationMenu} from './AnalysisNavigation';
import {AnalysisActions} from './AnalysisActions';
import {addTranslations} from '../../app/i18n';
import {AnalysisWorkerClient} from './workerClient';
import {calculationInputsUnchanged,replaceCalculation,applyCalculationPatches} from './recalculation';
import {histogramDocument} from './histogramDocument';
import {datasetUnits} from '../../domain/dependencies';
import {plotAreas} from '../../domain/plotAreas';
import {fitContent} from '../../domain/fitContent';
import {ChartScene} from '../chart/ChartScene';
import {type AnalysisPanelProps} from './AnalysisPanel';
addTranslations({histogram:['Гистограмма распределения','Histogram'],histogramField:['Значения для распределения','Distribution values'],histogramBinning:['Интервалы','Bins'],histogramAuto:['Автоматически (Стерджес)','Automatic (Sturges)'],histogramManual:['Задать количество','Choose count'],histogramBins:['Количество интервалов','Number of bins'],histogramNormalization:['Высота столбцов','Bar heights'],histogramCount:['Количество наблюдений','Count'],histogramProbability:['Доля наблюдений','Proportion'],histogramDensity:['Плотность вероятности','Probability density'],histogramNewTab:['Результат откроется в отдельной вкладке с собственными осями и независимой копией исходных данных.','The result opens in a separate tab with its own axes and an independent copy of the source data.'],histogramBoundary:['Левая граница включена, правая исключена; последний интервал включает максимум.','Bins include the left edge and exclude the right; the last bin includes the maximum.'],histogramAutoHint:['Автоматически: ceil(log₂ n) + 1 интервалов. Для одинаковых значений — один интервал.','Automatic: ceil(log₂ n) + 1 bins. Constant values use one bin.'],histogramPreview:['Предпросмотр гистограммы','Histogram preview'],histogramObservations:['Наблюдений','Observations'],histogramRange:['Диапазон','Range'],HISTOGRAM_OPTIONS:['Проверьте выбранный столбец и нормировку.','Check the selected field and normalization.'],HISTOGRAM_BINS:['Укажите целое число интервалов от 1 до 4096.','Choose an integer bin count from 1 to 4096.'],HISTOGRAM_RESOLUTION:['Границы интервалов неразличимы при такой точности. Уменьшите число интервалов.','Bin edges cannot be distinguished at this precision. Use fewer bins.']});
type Preview={result:CalculationResult;snapshot:ProjectDocument;sourceId:string;parameters:Record<string,unknown>};
export function HistogramPanel({project:p,t,onChange,onClose,sourceSeriesId,calculationId,onOperation,onSourcePicked,onCreateGraph,onDataResults}:AnalysisPanelProps&{onOperation:(kind:CalculationKind)=>void}){
 const editing=p.calculations.find(c=>c.id===calculationId&&c.kind==='histogram'),initial=editing?.parameters;
 const [sourceId,setSourceId]=useState(editing?(p.series.find(s=>s.datasetId===editing.sourceDatasetIds[0])?.id??`dataset:${editing.sourceDatasetIds[0]}`):sourceSeriesId??p.series[0]?.id??''),[field,setField]=useState(String(initial?.field??'y')),[binning,setBinning]=useState(initial?.bins===undefined||initial.bins==='auto'?'auto':'manual'),[bins,setBins]=useState(Number(initial?.bins==='auto'?10:initial?.bins??10)),[normalization,setNormalization]=useState(String(initial?.normalization??'count')),[name,setName]=useState(String(initial?.resultName??'')),[preview,setPreview]=useState<Preview|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const client=useRef(new AnalysisWorkerClient()),version=useRef(0),latest=useRef(p);latest.current=p;
 const index=dependencyIndex(p),sources=p.datasets.filter(d=>!index.producers.has(d.id)||index.producers.get(d.id)?.status==='valid'),options=sources.map(d=>{const series=p.series.find(s=>s.datasetId===d.id);return [series?.id??`dataset:${d.id}`,d.name] as [string,string]}),source=p.datasets.find(d=>d.id===(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,'')));
 const cancel=()=>{version.current++;client.current.cancel();setBusy(false);setPreview(null)};
 useEffect(()=>{cancel();setError('')},[source?.points,sourceId,field,binning,bins,normalization,p.calculations,p.axes.x.unit,p.axes.y.unit]);
 useEffect(()=>()=>{version.current++;client.current.cancel()},[]);
 useEffect(()=>{if(!editing&&!options.some(([id])=>id===sourceId))setSourceId(options[0]?.[0]??'')},[sourceId,source,p.datasets]);
 const sourceArea=plotAreas(p)?.areas.find(a=>p.series.some(s=>s.datasetId===source?.id&&a.seriesIds.includes(s.id))),sourceAxes=sourceArea?.axes??p.axes;
 const sourceLabels=(initial?.sourceLabels as {x:string;y:string}|undefined)??{x:sourceAxes.x.label,y:sourceAxes.y.label};
 const args=()=>({field,bins:binning==='auto'?'auto':bins,normalization,sourceLabels});
 const showError=(e:unknown)=>{if(e instanceof Error&&e.name==='AbortError')return;setError(e instanceof MathError?e.code:'MATH_WORKER_FAILURE')};
 const run=async()=>{if(!source)return;if(index.producers.has(source.id)&&index.producers.get(source.id)?.status!=='valid'){setError('MATH_DEPENDENCY_INVALID');return}const token=++version.current,snapshot=p,parameters=args();setError('');setBusy(true);setPreview(null);try{const response=await client.current.run({type:'preview',kind:'histogram',points:source.points,parameters});if(token===version.current&&response.type==='preview')setPreview({result:response.result,snapshot,sourceId,parameters})}catch(e){if(token===version.current)showError(e)}finally{if(token===version.current)setBusy(false)}};
 const title=name.trim()||`${t('histogram')} · ${source?.name??''}`,labels={x:sourceLabels[field==='x'?'x':'y'],y:t(normalization==='count'?'histogramCount':normalization==='probability'?'histogramProbability':'histogramDensity')};
 const graph=useMemo(()=>preview?histogramDocument(preview.snapshot,preview.sourceId,preview.parameters,preview.result,title,labels):null,[preview,title,labels.x,labels.y]);
 const apply=()=>{
  if(!preview)return;
  try{
   if(!calculationInputsUnchanged(p,preview.snapshot))throw new MathError('MATH_PREVIEW_STALE');
   if(editing)onChange('UpdateCalculation',q=>{
    let next=replaceCalculation(q,editing.id,preview.parameters,preview.result,title);
    if(source&&q.series.filter(s=>s.visible).every(s=>s.datasetId===editing.resultDatasetId)){
     const unit=datasetUnits(q,source.id)[field==='x'?'x':'y'];
     next={...next,axes:{x:{...q.axes.x,label:labels.x,unit},y:{...q.axes.y,label:labels.y,unit:normalization==='density'&&unit?`1/(${unit})`:''}}};
     next={...next,viewport:fitContent(next,next.page.widthPx,next.page.heightPx)};
    }
    return next;
   });else if(graph)onCreateGraph?.(graph);
   cancel();
  }catch(e){showError(e)}
 };
 const recompute=async()=>{const snapshot=p,token=++version.current;setBusy(true);setError('');try{const response=await client.current.run({type:'recompute',project:snapshot});if(token===version.current&&response.type==='recompute'){if(!calculationInputsUnchanged(latest.current,snapshot))throw new MathError('MATH_PREVIEW_STALE');onChange('recalculate',q=>response.patches?applyCalculationPatches(q,snapshot,response.patches):q)}}catch(e){if(token===version.current)showError(e)}finally{if(token===version.current)setBusy(false)}};
 const previewId=useId(),previewRegion=useRef<HTMLElement>(null);
 const showPreview=()=>{
  const region=previewRegion.current,scroll=region?.closest('.panel-body');
  if(!region||!scroll)return;
  region.focus({preventScroll:true});
  const chart=region.querySelector('svg')??region;
  scroll.scrollTop+=chart.getBoundingClientRect().top-scroll.getBoundingClientRect().top;
 };
 return <Panel title={t('histogram')} onClose={onClose} t={t} className="analysis-panel histogram-panel" headerControl={!editing&&<OperationSelect operation="histogram" onChange={onOperation} t={t}/>} headerActions={<OperationMenu operation="histogram" onChange={onOperation} onDataResults={onDataResults} t={t} canChange={!editing}/>} footer={<AnalysisActions previewLink={preview&&graph?{id:previewId,show:showPreview}:undefined} busy={busy} canRun={!!source?.points.length} onRun={()=>void run()} onCancel={busy?cancel:onClose} onApply={preview&&graph?apply:undefined} canApply={!!editing||!!onCreateGraph} runLabel={t('uiHistogramBuild')} applyLabel={t(editing?'apply':'uiHistogramOpen')} reason={t('noData')} hint={!editing?t('uiHistogramDestination'):t('uiResultCurrent')} error={error?t(error):undefined} t={t}/>}>
  <ParameterGroup title={t('source')}><Select layout="stack" label={t('sourceSeries')} value={sourceId} items={options.length?options:[['',t('noData')]]} onChange={id=>{setSourceId(id);onSourcePicked?.(id)}} disabled={!!editing}/></ParameterGroup>
  <ParameterGroup title={t('uiDistribution')}>
  <SegmentControl label={t('histogramField')} value={field} items={['x','y'].map(f=>[f,f.toUpperCase()])} onChange={setField}/>
  <Select label={t('histogramBinning')} value={binning} items={['auto','manual'].map(v=>[v,t(v==='auto'?'histogramAuto':'histogramManual')])} onChange={setBinning}/>
  {binning==='manual'&&<NumberField label={t('histogramBins')} value={bins} min={1} max={4096} step={1} onChange={setBins}/>}
  <Select label={t('histogramNormalization')} value={normalization} items={['count','probability','density'].map(v=>[v,t(v==='count'?'histogramCount':v==='probability'?'histogramProbability':'histogramDensity')])} onChange={setNormalization}/>
  <ContextHelp label={t('uiMethodHelp')}>{t('histogramAutoHint')} {t('histogramBoundary')}</ContextHelp>
  </ParameterGroup>
  {preview&&graph&&<section id={previewId} ref={previewRegion} className="parameter-group" aria-label={t('preview')} tabIndex={-1}><h3>{t('preview')}</h3><div className="parameter-group-body"><svg role="img" aria-label={t('histogramPreview')} width="100%" viewBox="0 0 480 280"><ChartScene p={{...graph,legend:{...graph.legend,visible:false},page:{...graph.page,paddingPx:38}}} width={480} height={280} screen/></svg><dl className="analysis-summary"><dt>{t('histogramObservations')}</dt><dd>{preview.result.summary.n}</dd><dt>{t('histogramBins')}</dt><dd>{preview.result.summary.bins}</dd><dt>{t('histogramRange')}</dt><dd>{String(preview.result.summary.binMin)} … {String(preview.result.summary.binMax)}</dd></dl><Field label={t('name')}><input value={name} onChange={e=>setName(e.target.value)}/></Field></div></section>}
  {p.calculations.some(c=>c.status!=='valid')&&<button disabled={busy} onClick={()=>void recompute()}>{t('recalculate')}</button>}
 </Panel>;
}
