import {ParameterGroup,ContextHelp} from '../../../app/controls';
import {OperationSelect,OperationMenu} from '../AnalysisNavigation';
import {AnalysisActions} from '../AnalysisActions';
import {useEffect,useMemo,useRef,useState} from 'react';
import {X} from 'lucide-react';
import {Panel,Select,NumberField,Check,Field,FileButton} from '../../../app/controls';
import {addPairs,id,type CalculationKind,type ProjectDocument} from '../../../domain/model';
import {dependencyIndex} from '../../../domain/dependencies';
import {fitContent} from '../../../domain/fitContent';
import {type AnalysisPanelProps,PreviewPlot} from '../AnalysisPanel';
import {calculationInputsUnchanged} from '../recalculation';
import {XrdClient,nativeXrdAvailable} from './client';
import {applyXrdFit,xrdData,xrdRequest} from './operations';
import {initialXrdSettings,type XrdParameters,type XrdResult,type ImportedXrdScan} from './types';
import {XrdReport} from './XrdReport';
import './translations';
type Preview={result:XrdResult;snapshot:ProjectDocument;sourceId:string;parameters:XrdParameters};
type Radiation=ImportedXrdScan['radiation'];
export function XrdPanel({project:p,t,onChange,onClose,sourceSeriesId,calculationId,onOperation,onDataResults,onSourcePicked}:AnalysisPanelProps&{onOperation:(kind:CalculationKind)=>void}){
 const editing=p.calculations.find(c=>c.id===calculationId&&c.kind==='xrd-fit'),index=dependencyIndex(p),initial=editing?.parameters as unknown as XrdParameters|undefined;
 const [sourceId,setSourceId]=useState(editing?`dataset:${editing.sourceDatasetIds[0]}`:sourceSeriesId??p.series[0]?.id??''),[params,setParams]=useState<XrdParameters>(()=>initial?structuredClone({phases:initial.phases,settings:initial.settings,weightMode:initial.weightMode}):{phases:[],settings:initialXrdSettings(),weightMode:'counting'}),[name,setName]=useState(String(editing?.parameters.resultName??'')),[confirmed,setConfirmed]=useState(!!editing),[manual,setManual]=useState(!!initial?.settings.anchors),[anchorText,setAnchorText]=useState(initial?.settings.anchors?.anchors.map(a=>[a.two_theta_deg,a.level,a.tolerance].join('\t')).join('\n')??''),[reviewed,setReviewed]=useState(initial?.settings.anchors?.reviewed??false),[preview,setPreview]=useState<Preview|null>(null),[busy,setBusy]=useState(false),[stage,setStage]=useState('starting'),[error,setError]=useState(''),[banks,setBanks]=useState<ImportedXrdScan[]>([]),[bank,setBank]=useState('0'),[importName,setImportName]=useState('');
 const previewResult=preview?.result;
 const previewPoints=useMemo(()=>previewResult?{source:Array.from(previewResult.x,(x,i)=>({x,y:previewResult.observed[i]})),calculated:Array.from(previewResult.x,(x,i)=>({x,y:previewResult.calculated[i]}))}:null,[previewResult]);
 const native=nativeXrdAvailable(),client=useRef(new XrdClient()),version=useRef(0);
 const source=p.datasets.find(d=>d.id===(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,''))),s=params.settings;
 const cancel=()=>{version.current++;client.current.cancel();setBusy(false);setPreview(null)};
 useEffect(()=>{cancel();setError('')},[source?.points,source?.uncertainty,sourceId,params,manual,anchorText,reviewed,confirmed,p.calculations]);
 useEffect(()=>()=>{version.current++;client.current.cancel()},[]);
 useEffect(()=>{if(editing||!source)return;const radiation=(p.extensions.diffractionRadiation as Record<string,Radiation>|undefined)?.[source.id];if(radiation)setParams(q=>({...q,settings:{...q.settings,wavelength:radiation.wavelengths_a[0],wavelength2:radiation.wavelengths_a[1]??null,ratio:radiation.relative_intensity.length===2?radiation.relative_intensity[1]/radiation.relative_intensity[0]:0}}))},[source?.id]);
 const patch=(change:Partial<typeof s>)=>setParams(q=>({...q,settings:{...q.settings,...change}}));
 const showError=(e:unknown)=>{if(e instanceof Error&&e.name==='AbortError')return;setError(e instanceof Error?e.message:String(e))};
 const parameters=():XrdParameters=>{
  if(!manual)return{...params,settings:{...s,anchors:null}};
  const rows=anchorText.trim().split(/\r?\n/).map(line=>line.trim().split(/[;\t ]+/).map(v=>Number(v.replace(',','.'))));
  if(rows.length<4||rows.length>64||rows.some(r=>r.length!==3||r.some(v=>!Number.isFinite(v))))throw new Error(t('xrd.anchorHint'));
  return{...params,settings:{...s,anchors:{anchors:rows.map(([two_theta_deg,level,tolerance])=>({two_theta_deg,level,tolerance})),reviewed,independent_of_profile:false,source:'APIO user supports'}}};
 };
 const run=async()=>{if(!source)return;cancel();const token=++version.current;setError('');setBusy(true);setStage('starting');try{const parametersNow=structuredClone(parameters()),snapshot=p,result=await client.current.run(xrdRequest(p,sourceId,parametersNow),setStage);if(version.current===token)setPreview({result,snapshot,sourceId,parameters:parametersNow})}catch(e){if(version.current===token)showError(e)}finally{if(version.current===token)setBusy(false)}};
 const apply=()=>{if(!confirmed||!preview||preview.sourceId!==sourceId)return;try{onChange(editing?'UpdateCalculation':'AddCalculation',q=>{if(!calculationInputsUnchanged(q,preview.snapshot))throw new Error('MATH_PREVIEW_STALE');return applyXrdFit(q,preview.sourceId,preview.parameters,preview.result,name.trim()||t('xrd-fit'),editing?.id)});setPreview(null)}catch(e){showError(e)}};
 const addCif=async(files:FileList|null)=>{if(!files)return;try{if(params.phases.length+files.length>6||Array.from(files).some(f=>f.size>1024*1024))throw new Error('XRD_CIF_LIMIT');const phases=await Promise.all(Array.from(files,async file=>({id:id(),name:file.name.replace(/\.cif$/i,''),text:await file.text()})));setParams(q=>({...q,phases:[...q.phases,...phases]}))}catch(e){showError(e)}};
 const addBank=(scan:ImportedXrdScan,filename:string)=>{
  let created='';onChange('ImportData',q=>{let next=addPairs(q,scan.x.map((x,i)=>({x,y:scan.y[i],errorY:1/Math.sqrt(scan.weights[i])})),filename,{kind:'import',displayName:filename});const d=next.datasets.at(-1)!;created=d.id;next={...next,extensions:{...next.extensions,diffractionRadiation:{...(next.extensions.diffractionRadiation as Record<string,Radiation>|undefined),[d.id]:scan.radiation},datasetUnits:{...(next.extensions.datasetUnits as Record<string,{x:string;y:string}>|undefined),[d.id]:{x:'° 2θ',y:'counts'}}},series:next.series.map(a=>a.datasetId===d.id?{...a,errorBars:{x:false,y:false,capSizePt:3,widthPt:.8,color:a.style.stroke}}:a)};if(!q.datasets.length)next={...next,axes:{x:{...q.axes.x,label:'2θ',unit:'°'},y:{...q.axes.y,label:t('intensity'),unit:'counts'}},viewport:fitContent(next,next.page.widthPx,next.page.heightPx)};return next});
  if(created){setSourceId(`dataset:${created}`);onSourcePicked?.(`dataset:${created}`);setParams(q=>({...q,weightMode:'uncertainty'}));setConfirmed(true);setBanks([])}
 };
 const openScan=async(file:File|undefined)=>{if(!file)return;cancel();const token=++version.current;setError('');setBusy(true);try{if(file.size>16*1024*1024)throw new Error('XRD_IMPORT_SIZE');const bytes=Array.from(new Uint8Array(await file.arrayBuffer()));const result=await client.current.run({action:'read',name:file.name,bytes});if(token!==version.current)return;if(result.length===1)addBank(result[0],file.name);else{setBanks(result);setBank('0');setImportName(file.name)}}catch(e){if(version.current===token)showError(e)}finally{if(version.current===token)setBusy(false)}};
 const options=p.datasets.filter(d=>!index.producers.has(d.id)||index.producers.get(d.id)?.status==='valid').map(d=>[`dataset:${d.id}`,d.name] as [string,string]);
 const chosenSource=source?`dataset:${source.id}`:'',data=preview?xrdData(preview.result):editing?.data?.xrd;
 return <Panel title={t('xrd-fit')} onClose={onClose} t={t} className="analysis-panel xrd-panel" headerControl={!editing&&<OperationSelect operation={'xrd-fit'} onChange={onOperation} t={t}/>} headerActions={(!editing||onDataResults)?<OperationMenu operation={'xrd-fit'} onChange={onOperation} onDataResults={onDataResults} t={t} canChange={!editing}/>:undefined} footer={<AnalysisActions error={error?t(error)===error?`${t(error.split(':')[0])}${error.includes(':')?error.slice(error.indexOf(':')):''}`:t(error):undefined} busy={busy} canRun={native&&confirmed&&!!source&&!!params.phases.length&&s.wavelength>0} onRun={()=>void run()} onCancel={busy?cancel:onClose} onApply={confirmed&&preview&&previewPoints?apply:undefined} runLabel={t('run.'+'xrd-fit')} applyLabel={t(editing?'apply':'addResult')} reason={!native?t('uiDesktopOnly'):!source?t('noData'):!confirmed?t('uiConfirmXrd'):!params.phases.length?t('uiAddCif'):t('uiWavelengthRequired')} hint={t('uiResultCurrent')} t={t}/>}>



  <ParameterGroup title={t('source')}><Select layout="stack" label={t('sourceSeries')} value={chosenSource} items={options.length?options:[['',t('noData')]]} disabled={!!editing||busy} onChange={id=>{setSourceId(id);setConfirmed(false);onSourcePicked?.(id)}}/>
  {!editing&&<FileButton label={t('xrd.import')} accept=".txt,.rasx" disabled={!native||busy} onFiles={files=>void openScan(files?.[0])}/>}
  {banks.length>0&&<><Select label={t('xrd.bank')} value={bank} items={banks.map((b,i)=>[String(i),`${b.bank??i+1}: ${b.x.length} · ${b.x[0]}…${b.x.at(-1)}`])} onChange={setBank}/><button onClick={()=>addBank(banks[Number(bank)],`${importName} · ${Number(bank)+1}`)}>{t('xrd.importBank')}</button></>}
  <p className="analysis-note">{t('xrd.sourceHint')}</p><Check label={t('xrd.confirmSource')} value={confirmed} onChange={value=>{if(!value)cancel();setConfirmed(value)}}/>
  </ParameterGroup><section className="control-section"><h3>{t('xrd.phases')}</h3>{params.phases.map((phase,i)=><div key={phase.id} style={{display:'flex',alignItems:'center',gap:6}}><span style={{flex:1,minWidth:0,overflowWrap:'anywhere'}}>{i+1}. {phase.name}</span><button aria-label={`${t('xrd.remove')}: ${phase.name}`} onClick={()=>setParams(q=>({...q,phases:q.phases.filter(a=>a.id!==phase.id)}))} title={`${t('xrd.remove')}: ${phase.name}`}><X size={16}/></button></div>)}<FileButton label={t('xrd.addCif')} accept=".cif" multiple onFiles={files=>void addCif(files)}/></section>
  <section className="control-section"><h3>{t('xrd.radiation')}</h3><NumberField label={t('xrd.wavelength')} value={s.wavelength} min={.1} max={5} onChange={wavelength=>patch({wavelength})}/><Check label={t('xrd.doublet')} value={s.wavelength2!==null} onChange={v=>patch({wavelength2:v?s.wavelength:null})}/>{s.wavelength2!==null&&<><NumberField label={t('xrd.wavelength2')} value={s.wavelength2} min={.1} max={5} onChange={wavelength2=>patch({wavelength2})}/><NumberField label={t('xrd.ratio')} value={s.ratio} min={0} max={100} onChange={ratio=>patch({ratio})}/></>}<Select label={t('xrd.weights')} value={params.weightMode} items={['counting','uncertainty'].map(k=>[k,t('xrd.'+k)])} onChange={v=>setParams(q=>({...q,weightMode:v as XrdParameters['weightMode']}))}/></section>
  <details className="control-section" open><summary>{t('xrd.range')}</summary><NumberField label={t('xrd.min')} value={s.min_angle} min={0} max={170} onChange={min_angle=>patch({min_angle})}/><NumberField label={t('xrd.max')} value={s.max_angle} min={0} max={170} onChange={max_angle=>patch({max_angle})}/></details>
  <details className="control-section"><summary>{t('xrd.background')}</summary><Check label={t('xrd.autoAnchors')} value={!manual} onChange={v=>setManual(!v)}/>{manual&&<><Field label={t('xrd.manualAnchors')}><textarea value={anchorText} rows={6} onChange={e=>setAnchorText(e.target.value)}/></Field><Check label={t('xrd.reviewed')} value={reviewed} onChange={setReviewed}/></>}<p className="analysis-note">{t('xrd.anchorHint')}</p><NumberField label={t('xrd.step')} value={s.background_step} min={2} max={180} onChange={background_step=>patch({background_step})}/><NumberField label={t('xrd.flex')} value={s.background_flex} min={0} max={10} onChange={background_flex=>patch({background_flex})}/></details>
  <details className="control-section"><summary>{t('xrd.advanced')}</summary><NumberField label={t('xrd.cellRange')} value={s.cell_range*100} min={0} max={50} onChange={v=>patch({cell_range:v/100})}/><NumberField label={t('xrd.zero')} value={s.zero_range} min={0} max={1} onChange={zero_range=>patch({zero_range})}/><Check label={t('xrd.layered')} value={s.layered} onChange={layered=>patch({layered})}/><Check label={t('xrd.instrument')} value={!!s.instrument} onChange={v=>patch({instrument:v?[0,0,0]:null})}/>{s.instrument&&(['U','V','W'] as const).map((key,i)=><NumberField key={key} label={key} value={s.instrument![i]} onChange={v=>patch({instrument:s.instrument!.map((n,j)=>j===i?v:n) as [number,number,number]})}/>)}<p className="analysis-note">{t('xrd.instrumentHint')}</p></details>
  <Check label={t('xrd.wpd')} value={s.wpd} onChange={wpd=>patch({wpd})}/><ContextHelp label={t('uiMethodHelp')}>{t('xrd.wpdHint')} {t('xrd.instrumentHint')}</ContextHelp>

  {busy&&<p role="status">{t(stage==='phases'?'xrd.phasesStage':stage==='fit'?'xrd.fitStage':stage==='wpd'?'xrd.wpdStage':'xrd.starting')}</p>}

  {preview&&previewPoints&&<><PreviewPlot source={previewPoints.source} points={previewPoints.calculated} t={t}/><Field label={t('name')}><input value={name} onChange={e=>setName(e.target.value)}/></Field></>}
  {data&&<XrdReport data={data} t={t}/>}
 </Panel>;
}
