import {useState} from 'react';
import {Field,ContextHelp,type T} from '../../../app/controls';
import type {XrdFcjGeometry} from './fcj';

export function FcjControls({geometry,onChange,disabled,t}:{geometry:XrdFcjGeometry|undefined;onChange:(g:XrdFcjGeometry|undefined)=>void;disabled:boolean;t:T}){
 const [fields,setFields]=useState(()=>({radius_mm:geometry?String(geometry.radius_mm):'',sample_height_mm:geometry?String(geometry.sample_height_mm):'',detector_height_mm:geometry?String(geometry.detector_height_mm):''}));
 const labels={radius_mm:'fcj.radius',sample_height_mm:'fcj.sample',detector_height_mm:'fcj.detector'};
 const update=(key:keyof typeof fields,value:string)=>{
  const next={...fields,[key]:value};setFields(next);
  const parse=(s:string)=>s.trim()?Number(s.replace(',','.')):NaN;
  const radius_mm=parse(next.radius_mm),sample_height_mm=parse(next.sample_height_mm),detector_height_mm=parse(next.detector_height_mm);
  onChange([radius_mm,sample_height_mm,detector_height_mm].every(Number.isFinite)?{model:'parallel-rectangular',radius_mm,sample_height_mm,detector_height_mm}:undefined);
 };
 return <section className="control-section"><h3>{t('fcj.geometry')}</h3>
  <p className="analysis-note">{t('fcj.fixedGeometry')}</p>
  {(Object.keys(fields) as (keyof typeof fields)[]).map(key=><Field key={key} label={t(labels[key])}><input inputMode="decimal" value={fields[key]} disabled={disabled} onChange={e=>update(key,e.target.value)}/></Field>)}
  <ContextHelp label={t('uiMethodHelp')}>{t('fcj.geometryHint')}</ContextHelp>
 </section>;
}
