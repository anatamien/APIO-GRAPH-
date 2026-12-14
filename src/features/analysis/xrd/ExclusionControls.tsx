import {useState,type KeyboardEvent} from 'react';
import {X} from 'lucide-react';
import {Field} from '../../../app/controls';
import type {XrdExclusionRange,XrdExclusionSummary} from './types';
import {normalizeExclusions} from './exclusions';
import './refinement.css';

export function ExclusionControls({ranges,counts,onChange,t}:{ranges:XrdExclusionRange[];counts?:Omit<XrdExclusionSummary,'ranges'>;onChange:(ranges:XrdExclusionRange[])=>void;t:(k:string)=>string}){
 const [from,setFrom]=useState(''),[to,setTo]=useState(''),[open,setOpen]=useState(ranges.length>0);
 const a=Number(from.replace(',','.')),b=Number(to.replace(',','.')),complete=!!from.trim()&&!!to.trim(),valid=complete&&Number.isFinite(a)&&Number.isFinite(b)&&a>=0&&a<b&&b<=170,limit=ranges.length>=64;
 const add=()=>{if(!valid||limit)return;onChange(normalizeExclusions([...ranges,[a,b]]));setFrom('');setTo('');};
 const key=(e:KeyboardEvent<HTMLInputElement>)=>{if(e.key==='Enter'&&valid&&!limit){e.preventDefault();add()}if(e.key==='Escape'){setFrom('');setTo('');}};
 return <details className="control-section xrd-exclusions" open={open} onToggle={e=>setOpen(e.currentTarget.open)}>
  <summary>{t('xrd.exclusions')}</summary>
  <p className="analysis-note">{t('xrd.exclusionHint')}</p>
  <Field label={t('xrd.excludeFrom')}><input inputMode="decimal" value={from} title={from} onChange={e=>setFrom(e.target.value)} onKeyDown={key}/></Field>
  <Field label={t('xrd.excludeTo')}><input inputMode="decimal" value={to} title={to} onChange={e=>setTo(e.target.value)} onKeyDown={key}/></Field>
  <button type="button" className="xrd-add-exclusion" disabled={!valid||limit} title={limit?t('XRD_EXCLUSION_LIMIT'):!valid?t('XRD_EXCLUSION_RANGE'):t('xrd.addExclusion')} onClick={add}>{t('xrd.addExclusion')}</button>
  {complete&&!valid&&<p className="analysis-note" role="alert">{t('XRD_EXCLUSION_RANGE')}</p>}
  {limit&&<p className="analysis-note" role="status">{t('XRD_EXCLUSION_LIMIT')}</p>}
  {!!ranges.length&&<ul className="xrd-exclusion-list">{ranges.map(([a,b],i)=><li key={`${a}/${b}`}><span title={`${a} — ${b}°`}>{a} — {b}°</span><button type="button" className="icon" title={t('xrd.removeExclusion')} aria-label={`${t('xrd.removeExclusion')} ${a} — ${b}°`} onClick={()=>onChange(ranges.filter((_,at)=>at!==i))}><X size={14}/></button></li>)}</ul>}
  {counts&&!!ranges.length&&<p className="analysis-note" role="status">{t('xrd.includedCount')}: {counts.included_count} · {t('xrd.excludedCount')}: {counts.excluded_count}</p>}
 </details>;
}
