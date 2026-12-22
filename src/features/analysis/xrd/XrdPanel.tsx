import {addTranslations} from '../../../app/i18n';
import {RmrslnImport} from './rmrsln/Import';
import {RmrslnReport} from './rmrsln/Report';
import {RmrslnCellControls} from './rmrsln/CellControls';
import {isRmrsRefinedCell,rmrsCellOption,withoutRmrsCells} from './rmrsln/cell';
import {RmrslnRecipeReview} from './rmrsln/RecipeReview';
import {planRmrslnRecipe} from './rmrsln/recipe';
import {importRmrsln,rmrslnRecord} from './rmrsln/operations';
import {ContextHelp} from '../../../app/controls';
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
import {CalibrationLinkControls} from './calibration/CalibrationLinkControls';
import {resolveXrdParameters} from './calibration/link';
import {RefinementControls,initialRefinement} from './RefinementControls';
import {assertProfileModel,changeProfile} from './profile';
import {FcjControls} from './FcjControls';
import {ExclusionControls} from './ExclusionControls';
import {exclusionCounts} from './exclusions';
import type {XrdExclusionRange} from './types';
import {DecompositionControls} from './DecompositionControls';
import {assertDecompositionParameters} from './decomposition';
import {captureStructuralMode,changeXrdMethod,type StructuralModeSnapshot,type XrdAnalysisMethod} from './decompositionMode';
import type {XrdDecompositionSettings,XrdRadiationLine} from './types';
import {SpectrumControls} from './SpectrumControls';
import {StructureInspection,useStructureInspection} from './StructureInspection';
import {JointStructurePilot,SavedJointStructureReport} from './JointStructurePilot';
import {getJointStructureSnapshot,saveJointStructureSnapshot} from './jointStructureProject';
import {clearRadiationLines} from './spectrum';
import './spectrumPanelTranslations';
type Preview={result:XrdResult;snapshot:ProjectDocument;sourceId:string;parameters:XrdParameters};
type Radiation=ImportedXrdScan['radiation'];
addTranslations({'xrd.importScanHeading':['Импорт измерения','Import measurement']});

function savedSetup(initial:XrdParameters):XrdParameters {return structuredClone({phases:initial.phases,settings:initial.settings,weightMode:initial.weightMode,...(initial.calibrationId?{calibrationId:initial.calibrationId,calibrationConditionsConfirmed:initial.calibrationConditionsConfirmed,calibrationScope:initial.calibrationScope}:{}),...(initial.refinement?{refinement:initial.refinement}:{})});}

export function XrdPanel({project:p,t,onChange,onClose,choose,sourceSeriesId,calculationId,onOperation,onDataResults,onSourcePicked}:AnalysisPanelProps&{onOperation:(kind:CalculationKind)=>void}){
 const editing=p.calculations.find(c=>c.id===calculationId&&c.kind==='xrd-fit'),index=dependencyIndex(p),initial=editing?.parameters as unknown as XrdParameters|undefined;
 const [sourceId,setSourceId]=useState(editing?`dataset:${editing.sourceDatasetIds[0]}`:sourceSeriesId??p.series[0]?.id??''),[params,setParams]=useState<XrdParameters>(()=>initial?savedSetup(initial):{phases:[],settings:initialXrdSettings(),weightMode:'counting'}),[name,setName]=useState(String(editing?.parameters.resultName??'')),[confirmed,setConfirmed]=useState(!!editing),[manual,setManual]=useState(!!initial?.settings.anchors),[anchorText,setAnchorText]=useState(initial?.settings.anchors?.anchors.map(a=>[a.two_theta_deg,a.level,a.tolerance].join('\t')).join('\n')??''),[reviewed,setReviewed]=useState(initial?.settings.anchors?.reviewed??false),[preview,setPreview]=useState<Preview|null>(null),[busy,setBusy]=useState(false),[stage,setStage]=useState('starting'),[error,setError]=useState(''),[banks,setBanks]=useState<ImportedXrdScan[]>([]),[bank,setBank]=useState('0'),[importName,setImportName]=useState(''),[inspectionReady,setInspectionReady]=useState(false),[parameterInspectionPending,setInspectionPending]=useState(false);
 const appliedParameters=useRef(params),discardPending=useRef(false);
 const hasPendingSetup=!!preview||(params!==appliedParameters.current&&(params.phases.length>0||appliedParameters.current.phases.length>0));
 const closeSetup=()=>{
  if(!hasPendingSetup||!choose){onClose();return}
  if(discardPending.current)return;
  discardPending.current=true;
  void choose(t('xrd.discardSetupPrompt'),[{key:'cancel',text:t('xrd.keepEditing')},{key:'discard',text:t('xrd.discardSetup')}]).then(answer=>{
   discardPending.current=false;
   if(answer==='discard')onClose();
  });
 };
 const cifInspection=useStructureInspection(params.phases),inspectionPending=parameterInspectionPending||cifInspection.pending;
 const [importBusy,setImportBusy]=useState(false);
 const [pilotBusy,setPilotBusy]=useState(false);
 const storedJoint=useMemo(()=>getJointStructureSnapshot(p),[p]);
 const [rmrsDraftId,setRmrsDraftId]=useState<string>();
 const [independent,setIndependent]=useState(initial?.settings.anchors?.independent_of_profile??false);
 const methodHistory=useRef<{structural?:StructuralModeSnapshot;decomposition?:XrdDecompositionSettings}>({});
 // Undo/Redo can replace the saved calculation without closing this editor.
 const lastSavedSetup=useRef(initial);
 useEffect(()=>{
  if(lastSavedSetup.current===initial)return;
  lastSavedSetup.current=initial;
  if(!initial)return;
  const restored=savedSetup(initial);
  appliedParameters.current=restored;
  methodHistory.current={};
  setParams(restored);
  setConfirmed(true);
  setName(String(editing?.parameters.resultName??''));
  const anchors=restored.settings.anchors;
  setManual(!!anchors);
  setAnchorText(anchors?.anchors.map(a=>[a.two_theta_deg,a.level,a.tolerance].join('\t')).join('\n')??'');
  setReviewed(anchors?.reviewed??false);
  setIndependent(anchors?.independent_of_profile??false);
 },[initial,editing?.parameters.resultName]);
 const previewResult=preview?.result;
 const previewPoints=useMemo(()=>previewResult?{source:Array.from(previewResult.x,(x,i)=>({x,y:previewResult.observed[i]})),calculated:Array.from(previewResult.x,(x,i)=>({x,y:previewResult.calculated[i]}))}:null,[previewResult]);
 const native=nativeXrdAvailable(),client=useRef(new XrdClient()),version=useRef(0);
 const source=p.datasets.find(d=>d.id===(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,''))),s=params.settings;
 const lastSupportSource=useRef(source?.id);
 useEffect(()=>{
  if(lastSupportSource.current===source?.id)return;
  lastSupportSource.current=source?.id;
  setReviewed(false);
  setIndependent(false);
 },[source?.id]);
 const validAngleRange=s.min_angle<s.max_angle;
 const sourceRecord=source?rmrslnRecord(p,source.id):undefined;
 const archiveOnly=!!sourceRecord&&sourceRecord.measurementDatasetId!==source?.id;
 const {datasets,extensions}=p;
 const rmrsCellRecord=sourceRecord&&!archiveOnly&&s.decomposition?sourceRecord:undefined;
 const rmrsCellOptions=useMemo(()=>params.phases.map(phase=>rmrsCellRecord?rmrsCellOption(rmrsCellRecord,phase):undefined),[params.phases,rmrsCellRecord]);
 const rmrsCellsInvalid=params.phases.some((phase,i)=>isRmrsRefinedCell(phase.text)&&rmrsCellOptions[i]?.selected!=='refined');
 const rmrsPlan=useMemo(()=>!editing&&sourceRecord?planRmrslnRecipe({datasets,extensions},sourceRecord):undefined,[datasets,extensions,editing,sourceRecord]);
 const cancel=()=>{version.current++;client.current.cancel();setBusy(false);setPreview(null)};
 const resetRmrsDraft=()=>{cancel();setRmrsDraftId(undefined);methodHistory.current={};setName('');setConfirmed(false);setManual(false);setAnchorText('');setReviewed(false);setIndependent(false);setParams({phases:[],settings:initialXrdSettings(),weightMode:'counting'});};
 const useRmrsDraft=()=>{
  if(!rmrsPlan?.settings||archiveOnly||source?.id!==rmrsPlan.sourceId||busy||importBusy||inspectionPending)return;
  resetRmrsDraft();
  const {radiation_lines}=rmrsPlan.settings;
  const draft={phases:[],settings:{...initialXrdSettings(),...rmrsPlan.settings,wavelength:radiation_lines?.[0].wavelength_a??rmrsPlan.settings.wavelength??0,wavelength2:null,ratio:0},weightMode:rmrsPlan.weightMode};
  setParams(radiation_lines?changeXrdMethod(draft,'pawley'):draft);
  setRmrsDraftId(rmrsPlan.sourceId);
 };
 useEffect(()=>{cancel();setError('')},[source?.points,source?.uncertainty,sourceId,params,manual,anchorText,reviewed,independent,confirmed,p.calculations]);
 useEffect(()=>()=>{version.current++;client.current.cancel()},[]);
 useEffect(()=>{if(editing||!source||sourceRecord)return;const radiation=(p.extensions.diffractionRadiation as Record<string,Radiation>|undefined)?.[source.id];if(radiation)setParams(q=>({...q,settings:{...q.settings,wavelength:radiation.wavelengths_a[0],wavelength2:radiation.wavelengths_a[1]??null,ratio:radiation.relative_intensity.length===2?radiation.relative_intensity[1]/radiation.relative_intensity[0]:0}}))},[source?.id]);
 const patch=(change:Partial<typeof s>)=>setParams(q=>({...q,settings:{...q.settings,...change}}));
 const setRadiationLines=(lines:XrdRadiationLine[])=>patch({radiation_lines:lines,wavelength:lines[0]?.wavelength_a??0,wavelength2:null,ratio:0});
 const toggleRadiationLines=(active:boolean)=>{
  if(!active){setParams(q=>({...q,settings:clearRadiationLines(q.settings)}));setConfirmed(false);return;}
  const lines=[{wavelength_a:s.wavelength,relative_intensity:1}];
  if(s.wavelength2!==null&&s.ratio>0)lines.push({wavelength_a:s.wavelength2,relative_intensity:s.ratio});
  setRadiationLines(lines);
 };
 const changeMethod=(method:XrdAnalysisMethod)=>{
  if(method==='structural'&&s.radiation_lines)setConfirmed(false);
  if(params.settings.decomposition)methodHistory.current.decomposition=structuredClone(params.settings.decomposition);
  else methodHistory.current.structural=captureStructuralMode(params);
  setParams(q=>changeXrdMethod(method==='structural'?{...q,phases:withoutRmrsCells(q.phases)}:q,method,methodHistory.current.structural,methodHistory.current.decomposition));
 };
 const calibrationError=useMemo(()=>{try{if(rmrsCellsInvalid)return 'RMRS_CELL_SOURCE';if(s.decomposition&&manual&&(!reviewed||!independent))return'XRD_DECOMPOSITION_BACKGROUND';const resolved=resolveXrdParameters(p,params,editing?.id);if(resolved.settings.decomposition)assertDecompositionParameters(resolved);else assertProfileModel(resolved);return ''}catch(e){return e instanceof Error?e.message:'XRD_CALIBRATION_RECORD'}},[p.calculations,p.datasets,params,editing?.id,manual,reviewed,independent,rmrsCellsInvalid]);
 const hasExclusions=!!s.excluded_ranges?.length;
 const training=useMemo(()=>hasExclusions&&source?exclusionCounts(source.points,s.excluded_ranges!,s.min_angle,s.max_angle):undefined,[hasExclusions,source?.points,s.excluded_ranges,s.min_angle,s.max_angle]);
 const setExclusions=(ranges:XrdExclusionRange[])=>setParams(q=>{
  const settings={...q.settings};if(ranges.length)settings.excluded_ranges=ranges;else delete settings.excluded_ranges;
  return {...q,settings,...(ranges.length&&!q.refinement&&!settings.decomposition?{refinement:initialRefinement()}:{})};
 });
 const showError=(e:unknown)=>{if(e instanceof Error&&e.name==='AbortError')return;setError(e instanceof Error?e.message:String(e))};
 const parameters=():XrdParameters=>{
  if(!manual)return{...params,settings:{...s,anchors:null}};
  const rows=anchorText.trim().split(/\r?\n/).map(line=>line.trim().split(/[;\t ]+/).map(v=>Number(v.replace(',','.'))));
  if(rows.length<4||rows.length>64||rows.some(r=>r.length!==3||r.some(v=>!Number.isFinite(v))))throw new Error(t('xrd.anchorHint'));
  return{...params,settings:{...s,anchors:{anchors:rows.map(([two_theta_deg,level,tolerance])=>({two_theta_deg,level,tolerance})),reviewed,independent_of_profile:!!s.decomposition&&independent,source:'APIO user supports'}}};
 };
 const run=async()=>{if(!source)return;cancel();const token=++version.current;setError('');setBusy(true);setStage('starting');try{const parametersNow=structuredClone(resolveXrdParameters(p,parameters(),editing?.id)),snapshot=p,result=await client.current.run(xrdRequest(p,sourceId,parametersNow,editing?.id),setStage);if(version.current===token)setPreview({result,snapshot,sourceId,parameters:parametersNow})}catch(e){if(version.current===token)showError(e)}finally{if(version.current===token)setBusy(false)}};
 const apply=()=>{if(!confirmed||!preview||preview.sourceId!==sourceId)return;try{onChange(editing?'UpdateCalculation':'AddCalculation',q=>{if(!calculationInputsUnchanged(q,preview.snapshot))throw new Error('MATH_PREVIEW_STALE');return applyXrdFit(q,preview.sourceId,preview.parameters,preview.result,name.trim()||t('xrd-fit'),editing?.id)});appliedParameters.current=params;setPreview(null)}catch(e){showError(e)}};
 const addCif=async(files:FileList|null)=>{if(!files)return;try{if(params.phases.length+files.length>6||Array.from(files).some(f=>f.size>1024*1024))throw new Error('XRD_CIF_LIMIT');const phases=await Promise.all(Array.from(files,async file=>({id:id(),name:file.name.replace(/\.cif$/i,''),text:await file.text()})));setParams(q=>({...q,phases:[...q.phases,...phases]}))}catch(e){showError(e)}};
 const addBank=(scan:ImportedXrdScan,filename:string)=>{
  let created='';onChange('ImportData',q=>{let next=addPairs(q,scan.x.map((x,i)=>({x,y:scan.y[i],errorY:1/Math.sqrt(scan.weights[i])})),filename,{kind:'import',displayName:filename});const d=next.datasets.at(-1)!;created=d.id;next={...next,extensions:{...next.extensions,diffractionRadiation:{...(next.extensions.diffractionRadiation as Record<string,Radiation>|undefined),[d.id]:scan.radiation},datasetUnits:{...(next.extensions.datasetUnits as Record<string,{x:string;y:string}>|undefined),[d.id]:{x:'° 2θ',y:'counts'}}},series:next.series.map(a=>a.datasetId===d.id?{...a,errorBars:{x:false,y:false,capSizePt:3,widthPt:.8,color:a.style.stroke}}:a)};if(!q.datasets.length)next={...next,axes:{x:{...q.axes.x,label:'2θ',unit:'°'},y:{...q.axes.y,label:t('intensity'),unit:'counts'}},viewport:fitContent(next,next.page.widthPx,next.page.heightPx)};return next});
  if(created){setSourceId(`dataset:${created}`);onSourcePicked?.(`dataset:${created}`);setParams(q=>({...q,phases:withoutRmrsCells(q.phases),settings:clearRadiationLines(q.settings),weightMode:'uncertainty'}));setConfirmed(true);setBanks([])}
 };
 const openScan=async(file:File|undefined)=>{if(!file)return;cancel();const token=++version.current;setError('');setBusy(true);try{if(file.size>16*1024*1024)throw new Error('XRD_IMPORT_SIZE');const bytes=Array.from(new Uint8Array(await file.arrayBuffer()));const result=await client.current.run({action:'read',name:file.name,bytes});if(token!==version.current)return;if(result.length===1)addBank(result[0],file.name);else{setBanks(result);setBank('0');setImportName(file.name)}}catch(e){if(version.current===token)showError(e)}finally{if(version.current===token)setBusy(false)}};
 const options=p.datasets.filter(d=>!index.producers.has(d.id)||index.producers.get(d.id)?.status==='valid').map(d=>[`dataset:${d.id}`,d.name] as [string,string]);
 const chosenSource=source?`dataset:${source.id}`:'',data=preview?xrdData(preview.result):editing?.data?.xrd;
 const scanImports=<>
  {!editing&&<FileButton label={t('xrd.import')} accept=".txt,.rasx" disabled={!native||busy||importBusy||inspectionPending} onFiles={files=>void openScan(files?.[0])}/>}
  {banks.length>0&&<><Select label={t('xrd.bank')} value={bank} items={banks.map((b,i)=>[String(i),`${b.bank??i+1}: ${b.x.length} · ${b.x[0]}…${b.x.at(-1)}`])} onChange={setBank}/><button onClick={()=>addBank(banks[Number(bank)],`${importName} · ${Number(bank)+1}`)}>{t('xrd.importBank')}</button></>}
  {!editing&&<RmrslnImport onBusy={setImportBusy} disabled={!native||busy||inspectionPending} t={t} onImport={(result,filename)=>{
   let created='';onChange('ImportData',q=>{const imported=importRmrsln(q,result,filename);created=imported.sourceId;return imported.project});
   if(created){resetRmrsDraft();setSourceId(`dataset:${created}`);onSourcePicked?.(`dataset:${created}`);}
  }}/>}
 </>;
 return <Panel title={t('xrd-fit')} onClose={closeSetup} onEscape={()=>{if(!hasPendingSetup||!choose)return false;closeSetup();return true}} t={t} className="analysis-panel xrd-panel" headerControl={!editing&&<OperationSelect operation={'xrd-fit'} onChange={onOperation} t={t}/>} headerActions={(!editing||onDataResults)?<OperationMenu operation={'xrd-fit'} onChange={onOperation} onDataResults={onDataResults} t={t} canChange={!editing}/>:undefined} footer={<AnalysisActions error={error?t(error)===error?`${t(error.split(':')[0])}${error.includes(':')?error.slice(error.indexOf(':')):''}`:t(error):undefined} busy={busy} canRun={!pilotBusy&&!importBusy&&!cifInspection.pending&&!archiveOnly&&validAngleRange&&!calibrationError&&native&&confirmed&&!!source&&!!params.phases.length&&s.wavelength>0&&(!params.refinement||inspectionReady)&&(!training||training.included_count>=40)} onRun={()=>void run()} onCancel={busy?cancel:closeSetup} onApply={confirmed&&preview&&previewPoints?apply:undefined} runLabel={t('run.'+'xrd-fit')} applyLabel={t(editing?'apply':'addResult')} reason={cifInspection.pending?t('cifCheck.pending'):archiveOnly?t('RMRS_ARCHIVE_NOT_MEASUREMENT'):!validAngleRange?t('xrd.angleRangeOrder'):calibrationError?t(calibrationError):!native?t('uiDesktopOnly'):!source?t('noData'):!confirmed?t('uiConfirmXrd'):!params.phases.length?t('uiAddCif'):training&&training.included_count<40?t('XRD_EXCLUSION_TRAINING'):params.refinement&&s.wavelength>0&&!inspectionReady?t('xrd.checkParameters'):t('uiWavelengthRequired')} hint={t('uiResultCurrent')} t={t}/>}>



  <section className="control-section" aria-label={t('source')}><Select label={t('sourceSeries')} value={chosenSource} items={options.length?options:[['',t('noData')]]} disabled={!!editing||busy||importBusy} onChange={id=>{if(rmrslnRecord(p,id.replace(/^dataset:/,'')))resetRmrsDraft();else{setRmrsDraftId(undefined);setParams(q=>({...q,phases:withoutRmrsCells(q.phases),settings:clearRadiationLines(q.settings)}));}setSourceId(id);setConfirmed(false);onSourcePicked?.(id)}}/>
  <div style={{display:'grid',gridTemplateColumns:'minmax(0,1fr) max-content',alignItems:'center',gap:12}}>
   <Check label={t('xrd.confirmSource')} value={confirmed} onChange={value=>{if(!value)cancel();setConfirmed(value)}}/>
   <div style={{display:'flex',alignItems:'center',gap:6}}>
    <FileButton label={t('xrd.addCif')} accept=".cif" multiple onFiles={files=>void addCif(files)}/>
    {params.phases.length>0&&<span aria-hidden="true" title={t('xrd.cifFilesAdded')} style={{minWidth:'1.25em',textAlign:'center',fontVariantNumeric:'tabular-nums'}}>{params.phases.length}</span>}
   </div>
  </div>
  <span className="visually-hidden" aria-live="polite" aria-atomic="true">{params.phases.length>0?`${t('xrd.cifFilesAdded')}: ${params.phases.length}`:''}</span>
  <ContextHelp label={t('uiMethodHelp')}>{t('xrd.sourceHint')}</ContextHelp>

  {sourceRecord&&<RmrslnReport record={sourceRecord} t={t}/>}
  {archiveOnly&&<p className="analysis-note">{t('RMRS_ARCHIVE_NOT_MEASUREMENT')}</p>}
  {rmrsPlan&&!archiveOnly&&rmrsDraftId!==source?.id&&<RmrslnRecipeReview status={rmrsPlan.status} issueKeys={rmrsPlan.issues.map(issue=>`rmrs.recipe.issue.${issue}`)} details={rmrsPlan.settings?[{labelKey:'rmrs.recipe.range',value:`${rmrsPlan.settings.min_angle} \u2013 ${rmrsPlan.settings.max_angle}`},...(rmrsPlan.settings.wavelength!==undefined?[{labelKey:'rmrs.recipe.wavelength',value:String(rmrsPlan.settings.wavelength)}]:[]),{labelKey:'rmrs.recipe.weights',value:t(`rmrs.recipe.${rmrsPlan.weightMode}`)},...(rmrsPlan.settings.radiation_lines?[{labelKey:'rmrs.recipe.discreteLines',value:String(rmrsPlan.settings.radiation_lines.length)}]:[])]:[]} disabled={busy||importBusy||inspectionPending} onApply={useRmrsDraft} t={t}/>}
  {rmrsDraftId&&rmrsDraftId===source?.id&&<p role="status" className="analysis-note">{t('rmrs.recipe.active')}</p>}

  </section>
  <section className="control-section">{params.phases.length>0&&<h3>{t('xrd.phases')}</h3>}
   {params.phases.map((phase,i)=>{const cellOption=rmrsCellOptions[i];return <div key={phase.id}>
    <div style={{display:'flex',alignItems:'center',gap:6}}><span style={{flex:1,minWidth:0,overflowWrap:'anywhere'}}>{i+1}. {phase.name}</span><button aria-label={`${t('xrd.remove')}: ${phase.name}`} onClick={()=>setParams(q=>({...q,phases:q.phases.filter(a=>a.id!==phase.id)}))} title={`${t('xrd.remove')}: ${phase.name}`}><X size={16}/></button></div>
    {cellOption&&<RmrslnCellControls option={cellOption} disabled={busy||importBusy||inspectionPending} t={t}
     onChange={updated=>{cancel();setParams(q=>({...q,phases:q.phases.map(a=>a.id===updated.id?updated:a)}));}}/>}
    <StructureInspection phase={phase} inspection={cifInspection} native={native} disabled={busy||importBusy||parameterInspectionPending} t={t}/>
   </div>})}

   {rmrsCellRecord?.curveDatasetIds.some(c=>/^PDSample\/Phase\[/.test(c.path))&&(!params.phases.length||rmrsCellOptions.some(option=>!option))&&<p className="analysis-note">{t('rmrs.cell.hint')}</p>}
  </section>
  <Select label={t('decomposition.method')} value={s.decomposition?.method??'structural'} items={[["structural",t('decomposition.structural')],["pawley","Pawley"],["le-bail","Le Bail"]]} disabled={busy||importBusy||inspectionPending} onChange={method=>changeMethod(method as XrdAnalysisMethod)}/>
  <section className="control-section"><h3>{t('xrd.radiation')}</h3>{s.decomposition&&<Check label={t('spectrum.explicitToggle')} value={!!s.radiation_lines} onChange={toggleRadiationLines}/>}
   {s.radiation_lines?<SpectrumControls lines={s.radiation_lines} onChange={setRadiationLines} disabled={busy||importBusy} t={t}/>:<><NumberField label={t('xrd.wavelength')} value={s.wavelength} min={.1} max={5} onChange={wavelength=>patch({wavelength})}/><Check label={t('xrd.doublet')} value={s.wavelength2!==null} onChange={v=>patch({wavelength2:v?s.wavelength:null})}/>{s.wavelength2!==null&&<><NumberField label={t('xrd.wavelength2')} value={s.wavelength2} min={.1} max={5} onChange={wavelength2=>patch({wavelength2})}/><NumberField label={t('xrd.ratio')} value={s.ratio} min={0} max={100} onChange={ratio=>patch({ratio})}/></>}</>}<Select label={t('xrd.weights')} value={params.weightMode} items={['counting','uncertainty'].map(k=>[k,t('xrd.'+k)])} onChange={v=>setParams(q=>({...q,weightMode:v as XrdParameters['weightMode']}))}/></section>
  {!editing&&<section className="control-section"><h3>{t('xrd.importScanHeading')}</h3>{scanImports}</section>}
  <details className="control-section" open><summary>{t('xrd.range')}</summary><NumberField label={t('xrd.min')} value={s.min_angle} min={0} max={170} onChange={min_angle=>patch({min_angle})}/><NumberField label={t('xrd.max')} value={s.max_angle} min={0} max={170} onChange={max_angle=>patch({max_angle})}/></details>
  <ExclusionControls ranges={s.excluded_ranges??[]} counts={training} onChange={setExclusions} t={t}/>
  {manual&&hasExclusions&&<p className="analysis-note">{t('xrd.exclusionManualSupports')}</p>}
  <details className="control-section"><summary>{t('xrd.background')}</summary><Check label={t('xrd.autoAnchors')} value={!manual} onChange={v=>setManual(!v)}/>{manual&&<><Field label={t('xrd.manualAnchors')}><textarea value={anchorText} rows={6} onChange={e=>{setAnchorText(e.target.value);setReviewed(false);if(s.decomposition)setIndependent(false)}}/></Field><Check label={t('xrd.reviewed')} value={reviewed} onChange={setReviewed}/>{s.decomposition&&<Check label={t('decomposition.independentAnchors')} value={independent} onChange={setIndependent}/>}</>}<p className="analysis-note">{t('xrd.anchorHint')}</p><NumberField label={t('xrd.step')} value={s.background_step} min={2} max={180} onChange={background_step=>patch({background_step})}/><NumberField label={t('xrd.flex')} value={s.background_flex} min={0} max={10} onChange={background_flex=>patch({background_flex})}/></details>
  {s.decomposition?<DecompositionControls settings={s} onChange={patch} disabled={busy||importBusy} t={t}/>:<>
  <Select label={t('xrd.profile')} value={s.profile_model??'legacy'} items={[["legacy",t('xrd.profileLegacy')],["voigt",t('xrd.profileVoigt')],["split-voigt",t('xrd.profileSplitVoigt')],["fcj-voigt","Voigt + FCJ"]]} disabled={busy||importBusy} onChange={mode=>setParams(q=>changeProfile(q,mode))}/>
  {s.profile_model==='fcj-voigt'&&<FcjControls geometry={s.fcj_geometry} disabled={busy||importBusy} onChange={geometry=>setParams(q=>{const settings={...q.settings};if(geometry)settings.fcj_geometry=geometry;else delete settings.fcj_geometry;return{...q,settings}})} t={t}/>}
  {s.profile_model&&<ContextHelp label={t('uiMethodHelp')}>{t(s.profile_model==='fcj-voigt'?'fcj.profileHint':s.profile_model==='split-voigt'?'xrd.profileSplitHint':'xrd.profileHint')}</ContextHelp>}
  {s.profile_model==='split-voigt'&&<p className="analysis-note">{t('xrd.splitSizeUnavailable')}</p>}
  <CalibrationLinkControls project={p} parameters={params} onChange={setParams} t={t}/>
  <details className="control-section"><summary>{t('xrd.advanced')}</summary><NumberField label={t('xrd.cellRange')} value={s.cell_range*100} min={0} max={50} onChange={v=>patch({cell_range:v/100})}/><NumberField label={t('xrd.zero')} value={s.zero_range} min={0} max={1} onChange={zero_range=>patch({zero_range})}/><Check label={t('xrd.layered')} value={s.layered} onChange={layered=>patch({layered})}/>{!params.calibrationId&&<><Check label={t('xrd.instrument')} value={!!s.instrument} onChange={v=>patch({instrument:v?[0,0,0]:null})}/>{s.instrument&&(['U','V','W'] as const).map((key,i)=><NumberField key={key} label={key} value={s.instrument![i]} onChange={v=>patch({instrument:s.instrument!.map((n,j)=>j===i?v:n) as [number,number,number]})}/>)}</>}<p className="analysis-note">{t(s.profile_model==='fcj-voigt'?'fcj.intrinsicHint':s.profile_model==='split-voigt'?'xrd.instrumentSplitHint':'xrd.instrumentHint')}</p></details>
  {!editing&&!archiveOnly&&!s.decomposition&&source&&params.phases.length===2&&<JointStructurePilot
   points={source.points} phases={params.phases} wavelength={s.wavelength} ready={native&&confirmed&&s.wavelength>0&&!s.radiation_lines&&!(s.wavelength2!==null&&s.ratio>0)}
   disabled={busy||importBusy||inspectionPending} onBusy={setPilotBusy} hasSaved={!!storedJoint}
   onStore={(request,report)=>onChange(t('jointPilot.store'),current=>{
    if(current.project.id!==p.project.id)throw new Error('XRD_JOINT_RECIPE_SOURCE');
    return saveJointStructureSnapshot(current,source.id,request,report,[params.phases[0].name,params.phases[1].name]);
   })} t={t}/>}
  {!editing&&storedJoint&&<SavedJointStructureReport snapshot={storedJoint}
   sourceName={p.datasets.find(d=>d.id===storedJoint.sourceDatasetId)?.name} native={native} disabled={busy||importBusy||inspectionPending} onBusy={setPilotBusy} t={t}/>}
  <details className="control-section" open={!!params.refinement}><summary>{t('xrd.parameterControl')}</summary><fieldset className="xrd-control-toggle" disabled={hasExclusions||!!s.profile_model}><Check label={t('xrd.controlParameters')} value={!!params.refinement} onChange={enabled=>setParams(q=>{const next={...q};if(enabled)next.refinement=initialRefinement();else delete next.refinement;return next})}/></fieldset>{hasExclusions&&<p className="analysis-note">{t('xrd.exclusionRequiresControl')}</p>}{params.refinement&&<RefinementControls phases={params.phases} settings={params.settings} recipe={params.refinement} onChange={refinement=>setParams(q=>({...q,refinement}))} onReady={setInspectionReady} onInspecting={setInspectionPending} busy={busy||importBusy||cifInspection.pending} t={t}/>}</details>
  <Check label={t('xrd.wpd')} value={s.wpd} onChange={wpd=>patch({wpd})}/><ContextHelp label={t('uiMethodHelp')}>{t('xrd.wpdHint')} {t(s.profile_model==='fcj-voigt'?'fcj.intrinsicHint':s.profile_model==='split-voigt'?'xrd.instrumentSplitHint':'xrd.instrumentHint')}</ContextHelp>

  {params.refinement&&s.wpd&&<p className="analysis-note">{t('xrd.wpdLegacy')}</p>}
  </>}
  {busy&&<p role="status">{t(stage==='phases'?'xrd.phasesStage':stage==='fit'?(s.decomposition?'decomposition.fitting':'xrd.fitStage'):stage==='wpd'?'xrd.wpdStage':'xrd.starting')}</p>}

  {preview&&previewPoints&&<><PreviewPlot source={previewPoints.source} points={previewPoints.calculated} excludedRanges={preview.result.exclusions?.ranges} t={t}/><Field label={t('name')}><input value={name} onChange={e=>setName(e.target.value)}/></Field></>}
  {data&&<XrdReport data={data} t={t}/>}
 </Panel>;
}
