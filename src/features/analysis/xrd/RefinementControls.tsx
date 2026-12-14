import {useEffect,useRef,useState} from 'react';
import {NumberField,SegmentControl,ContextHelp} from '../../../app/controls';
import {XrdClient,nativeXrdAvailable} from './client';
import type {XrdCif,XrdParameterSpec,XrdParameterOverride,XrdRefinementRecipe,XrdSettings} from './types';
import './refinement.css';

export const initialRefinement=():XrdRefinementRecipe=>({version:1,algorithm:'bounded-lm-v1',overrides:[],links:[]});
export function parameterLabel(p:XrdParameterSpec,t:(k:string)=>string):string{
 if(p.id==='global/asymmetry')return t('xrd.parameter.asymmetry');
 if(p.id==='global/zero')return `${t('xrd.zeroValue')}, °`;
 const name=p.id.split('/').at(-1)!;
 if(p.id.includes('/cell/'))return `${name.replaceAll('alpha','α').replaceAll('beta','β').replaceAll('gamma','γ')}, ${p.unit}`;
 return `${t(`xrd.parameter.${name}`)}${p.unit==='1'?'':`, ${p.unit}`}`;
}
export function RefinementControls({phases,settings,recipe,onChange,onReady,onInspecting,busy,t}:{phases:XrdCif[];settings:XrdSettings;recipe:XrdRefinementRecipe;onChange:(recipe:XrdRefinementRecipe)=>void;onReady:(ready:boolean)=>void;onInspecting:(pending:boolean)=>void;busy:boolean;t:(k:string)=>string}){
 const {excluded_ranges:_excluded,...physical}=settings;void _excluded;
 const key=JSON.stringify(physical),physicalRef=useRef({key,settings:physical});
 if(physicalRef.current.key!==key)physicalRef.current={key,settings:physical};
 const inspectionSettings=physicalRef.current.settings;
 const [specs,setSpecs]=useState<XrdParameterSpec[]>([]),[pending,setPending]=useState(false),[error,setError]=useState(''),client=useRef(new XrdClient()),completed=useRef<{phases:XrdCif[];settings:XrdSettings}|null>(null);
 useEffect(()=>{
  if(busy||completed.current?.phases===phases&&completed.current.settings===inspectionSettings)return;
  let live=true;client.current.cancel();setSpecs([]);setError('');onReady(false);
  if(!nativeXrdAvailable()||!phases.length||inspectionSettings.wavelength<=0){setPending(false);return}
  setPending(true);onInspecting(true);
  void client.current.run({action:'parameters',phases,settings:inspectionSettings}).then(specs=>{if(live){completed.current={phases,settings:inspectionSettings};setSpecs(specs);onReady(true)}}).catch(error=>{if(live&&!(error instanceof DOMException&&error.name==='AbortError'))setError(error instanceof Error?error.message:String(error))}).finally(()=>{if(live){setPending(false);onInspecting(false)}});
  return()=>{live=false;client.current.cancel();onInspecting(false)};
 },[phases,inspectionSettings,onReady,onInspecting,busy]);
 const known=new Set(specs.map(p=>p.id)),unknown=specs.length>0&&(recipe.overrides.some(o=>!known.has(o.id))||recipe.links.some(l=>!known.has(l.target)||!known.has(l.source)));
 useEffect(()=>{onReady(!pending&&!error&&!unknown&&specs.length>0)},[pending,error,unknown,specs,onReady]);
 const patch=(p:XrdParameterSpec,change:Partial<XrdParameterOverride>)=>{
  const before=recipe.overrides.find(o=>o.id===p.id),next={...before,id:p.id,...change};
  onChange({...recipe,overrides:[...recipe.overrides.filter(o=>o.id!==p.id),next]});
 };
 const rows=(items:XrdParameterSpec[])=>items.map(p=>{
  const override=recipe.overrides.find(o=>o.id===p.id),value=override?.value??p.value,refine=override?.refine??p.refine,lower=override?.lower??p.lower,upper=override?.upper??p.upper,linked=recipe.links.find(l=>l.target===p.id),label=parameterLabel(p,t);
  return <fieldset key={p.id} className="xrd-parameter" disabled={busy||!!linked||p.lower===p.upper}>
   {linked?<div className="field"><span>{label}</span><output>{t('xrd.linkedParameter')}</output></div>:<NumberField label={label} value={value} min={lower} max={upper} onChange={value=>patch(p,{value})}/>}
   {!linked&&<SegmentControl label={`${t('xrd.parameterMode')}: ${label}`} value={refine?'refine':'fixed'} items={[["fixed",t('xrd.fixed')],["refine",t('xrd.refine')]]} onChange={mode=>patch(p,{refine:mode==='refine',value})}/>}
   <details className="xrd-parameter-limits"><summary>{t('xrd.parameterBounds')}</summary><NumberField label={t('xrd.lowerBound')} value={lower} min={p.lower} max={upper} onChange={lower=>patch(p,{lower})}/><NumberField label={t('xrd.upperBound')} value={upper} min={lower} max={p.upper} onChange={upper=>patch(p,{upper})}/></details>
  </fieldset>;
 });
 return <div className="xrd-refinement-controls">
  <ContextHelp label={t('uiMethodHelp')}>{t('xrd.refinementHint')}</ContextHelp>
  {pending&&<p role="status" className="analysis-note">{t('xrd.inspectParameters')}</p>}
  {(error||unknown)&&<p role="alert" className="analysis-note">{t(unknown?'XRD_PARAMETER_UNKNOWN':error.split(':')[0])}</p>}
  {phases.map((phase,i)=><details className="control-section" key={phase.id} open={i===0}><summary title={phase.name}>{phase.name}</summary>{rows(specs.filter(p=>p.id.startsWith(`phase/${phase.id}/`)))}</details>)}
  {rows(specs.filter(p=>p.id.startsWith('global/')))}
  {!!recipe.overrides.length||!!recipe.links.length?<button type="button" disabled={busy} onClick={()=>onChange(initialRefinement())}>{t('xrd.resetParameters')}</button>:null}
 </div>;
}
