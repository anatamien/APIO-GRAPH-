import {useEffect,useMemo,useRef,useState} from 'react';
import {Panel,ParameterGroup,Select,SegmentControl,Check,NumberField,Field,ContextHelp} from '../../../../app/controls';
import type {CalculationKind,ProjectDocument} from '../../../../domain/model';
import {dependencyIndex} from '../../../../domain/dependencies';
import {OperationSelect,OperationMenu} from '../../AnalysisNavigation';
import {AnalysisActions} from '../../AnalysisActions';
import {PreviewPlot,type AnalysisPanelProps} from '../../AnalysisPanel';
import {calculationInputsUnchanged} from '../../recalculation';
import {XrdClient,nativeXrdAvailable} from '../client';
import {calibrationRequest,defaultCalibrationParameters} from './request';
import {applyCalibration} from './operations';
import {assertCalibrationResult,calibrationCurve,sameRequest} from './validation';
import {CalibrationReport,calibrationNumber} from './CalibrationReport';
import type {CalibrationParameters,CalibrationResult} from './types';
import './translations';
import './calibration.css';
type Preview={result:CalibrationResult;parameters:CalibrationParameters;sourceId:string;snapshot:ProjectDocument};
export function CalibrationPanel({project:p,t,onChange,onClose,sourceSeriesId,calculationId,onOperation,onDataResults,onSourcePicked}:AnalysisPanelProps&{onOperation:(kind:CalculationKind)=>void}){
 const editing=p.calculations.find(c=>c.id===calculationId&&c.kind==='xrd-calibration'),index=dependencyIndex(p),initialSource=editing?`dataset:${editing.sourceDatasetIds[0]}`:sourceSeriesId??p.series[0]?.id??'';
 const [sourceId,setSourceId]=useState(initialSource),source=p.datasets.find(d=>d.id===(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,'')));
 const [params,setParams]=useState<CalibrationParameters>(()=>editing?structuredClone(editing.parameters) as unknown as CalibrationParameters:defaultCalibrationParameters(source?.points)),[confirmed,setConfirmed]=useState(!!editing),[name,setName]=useState(String(editing?.parameters.resultName??'')),[preview,setPreview]=useState<Preview|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const client=useRef(new XrdClient()),version=useRef(0),native=nativeXrdAvailable();
 const cancel=()=>{version.current++;client.current.cancel();setBusy(false);setPreview(null)};
 useEffect(()=>{cancel();setError('')},[source?.points,source?.uncertainty,sourceId,params,confirmed,p.calculations]);
 useEffect(()=>()=>{version.current++;client.current.cancel()},[]);
 const prepared=useMemo(()=>{try{return{request:calibrationRequest(p,sourceId,params),error:''}}catch(e){return{request:undefined,error:e instanceof Error?e.message:'XRD_CALIBRATION_INPUT'}}},[source?.points,source?.uncertainty,sourceId,params,p.calculations]);
 const patch=(change:Partial<CalibrationParameters>)=>setParams(q=>({...q,...change}));
 const run=async()=>{if(!prepared.request||!confirmed)return;cancel();const token=++version.current;setError('');setBusy(true);try{const parameters=structuredClone(params),snapshot=p,result=await client.current.run(prepared.request);assertCalibrationResult(result);if(!sameRequest(result.request,prepared.request.request))throw new Error('XRD_CALIBRATION_SOURCE');if(version.current===token)setPreview({result,parameters,sourceId,snapshot})}catch(e){if(version.current===token&&e instanceof Error&&e.name!=='AbortError')setError(e.message)}finally{if(version.current===token)setBusy(false)}};
 const apply=()=>{if(!preview)return;try{onChange(editing?'UpdateCalculation':'AddCalculation',q=>{if(!calculationInputsUnchanged(q,preview.snapshot))throw new Error('MATH_PREVIEW_STALE');return applyCalibration(q,preview.sourceId,preview.parameters,preview.result,name.trim()||t('cal.result'),editing?.id)});setPreview(null)}catch(e){setError(e instanceof Error?e.message:'XRD_CALIBRATION_RECORD')}};
 const curve=useMemo(()=>preview?calibrationCurve(preview.result):[],[preview]),reason=!native?'uiDesktopOnly':!confirmed?'cal.confirmRequired':prepared.error;
 const rows=source&&source.points.length<=512?source.points:[];
 return <Panel title={t('xrd-calibration')} onClose={onClose} t={t} className="analysis-panel xrd-calibration-panel" headerControl={!editing&&<OperationSelect operation="xrd-calibration" onChange={onOperation} t={t}/>} headerActions={<OperationMenu operation="xrd-calibration" onChange={onOperation} onDataResults={onDataResults} t={t} canChange={!editing}/>} footer={<AnalysisActions busy={busy} canRun={native&&confirmed&&!!prepared.request} onRun={()=>void run()} onCancel={busy?cancel:onClose} onApply={preview?apply:undefined} runLabel={t('cal.run')} applyLabel={t(editing?'apply':'addResult')} reason={reason?t(reason):undefined} error={error?t(error):undefined} hint={t('cal.destination')} t={t}/>}>
  <ParameterGroup title={t('cal.input')}>
   <Select label={t('sourceSeries')} value={sourceId} disabled={!!editing} items={[...p.series.map(s=>[s.id,s.name] as [string,string]),...p.datasets.filter(d=>!p.series.some(s=>s.datasetId===d.id)||`dataset:${d.id}`===sourceId).map(d=>[`dataset:${d.id}`,d.name] as [string,string])]} onChange={value=>{setSourceId(value);onSourcePicked?.(value);setConfirmed(false);const ds=index.datasets.get(p.series.find(s=>s.id===value)?.datasetId??value.replace(/^dataset:/,''));patch({holdout_ids:defaultCalibrationParameters(ds?.points).holdout_ids})}}/>
   <SegmentControl label={t('cal.quantity')} value={params.squared_input?'squared':'width'} items={[["width","FWHM"],["squared","FWHM²"]]} onChange={v=>patch({squared_input:v==='squared'})}/>
   <p className="analysis-note">{t('cal.warning')}</p>
   <Check label={t('cal.confirm')} value={confirmed} onChange={setConfirmed}/>
   <Check label={t('cal.sigma')} value={params.use_uncertainty} onChange={use_uncertainty=>patch({use_uncertainty})}/>
   <p className="analysis-note">{t(params.use_uncertainty?'cal.known':'cal.unknown')}</p>
  </ParameterGroup>
  <ParameterGroup title={t('cal.reference')}>
   {(['standard','reference_source','instrument','conditions'] as const).map((key,i)=><Field key={key} label={t(['cal.standard','cal.referenceSource','cal.instrument','cal.conditions'][i])}><input value={params[key]} maxLength={1000} title={params[key]} onChange={e=>patch({[key]:e.target.value})}/></Field>)}
   <NumberField label={t('cal.lambda')} value={params.wavelength} min={.1} max={5} onChange={wavelength=>patch({wavelength})}/>
   <Select label={t('cal.assumption')} value={params.specimen_assumption} items={[["negligible",t('cal.negligible')],["specified",t('cal.specified')]]} onChange={v=>patch({specimen_assumption:v as CalibrationParameters['specimen_assumption'],...(v==='negligible'?{reference:[0,0,0]}:{})})}/>
   {params.specimen_assumption==='specified'&&['U','V','W'].map((key,i)=><NumberField key={key} label={`${key} ref, °²`} value={params.reference[i]} onChange={v=>patch({reference:params.reference.map((a,j)=>j===i?v:a) as CalibrationParameters['reference']})}/>)}
   <ContextHelp label={t('uiMethodHelp')}>{t('cal.referenceHint')} {t('cal.geometry')}</ContextHelp>
  </ParameterGroup>
  <ParameterGroup title={t('cal.holdouts')} collapsible className="calibration-holdouts">
   <p className="analysis-note">{t('cal.holdoutHint')}</p><NumberField label={t('cal.tolerance')} value={params.tolerance*100} min={.001} max={100} onChange={v=>patch({tolerance:v/100})}/>
   <div className="calibration-table-wrap calibration-row-picker"><table><thead><tr><th>{t('cal.hold')}</th><th>{t('cal.row')}</th><th>2θ, °</th><th>{params.squared_input?'FWHM², °²':'FWHM, °'}</th></tr></thead><tbody>{rows.map((row,i)=><tr key={row.id}><td><input type="checkbox" aria-label={`${t('cal.holdoutRow')} ${i+1}`} checked={params.holdout_ids.includes(row.id)} onChange={e=>patch({holdout_ids:e.target.checked?[...params.holdout_ids,row.id]:params.holdout_ids.filter(id=>id!==row.id)})}/></td><td>{i+1}</td><td title={String(row.x)}>{calibrationNumber(row.x)}</td><td title={String(row.y)}>{calibrationNumber(row.y)}</td></tr>)}</tbody></table></div>
  </ParameterGroup>
  {(preview||editing?.data?.xrdCalibration)&&<ParameterGroup title={t(preview?'cal.preview':'cal.saved')}>
   {preview&&source&&<PreviewPlot source={source.points} points={curve} t={t}/>}
   <CalibrationReport result={preview?.result??editing!.data!.xrdCalibration!} t={t}/>
   <Field label={t('name')}><input value={name} onChange={e=>setName(e.target.value)}/></Field>
  </ParameterGroup>}
 </Panel>;
}
