import {Select,Check,type T} from '../../../../app/controls';
import type {ProjectDocument} from '../../../../domain/model';
import type {XrdParameters} from '../types';
import './translations';
import {calibrationScopeOf,calibrationScopeMatches,manualXrdInstrument} from './link';
export function CalibrationLinkControls({project:p,parameters:q,onChange,t}:{project:ProjectDocument;parameters:XrdParameters;onChange:(p:XrdParameters)=>void;t:T}){
 const records=p.calculations.filter(c=>c.kind==='xrd-calibration'&&c.data?.xrdCalibration&&(c.status==='valid'&&c.data.xrdCalibration.validation.passed||c.id===q.calibrationId)),selected=records.find(c=>c.id===q.calibrationId),r=selected?.data?.xrdCalibration;
 return <div className="calibration-link">
  <Select label={t('cal.link')} value={q.calibrationId??''} items={[["",t('cal.manual')],...records.map(c=>[c.id,`${String(c.parameters.resultName??t('xrd-calibration'))} · ${c.data!.xrdCalibration!.range.join('–')}°${c.status==='valid'?'':` · ${t(c.status)}`}`] as [string,string])]} onChange={id=>{
   if(!id){onChange(manualXrdInstrument(q))}
   else{const r=records.find(c=>c.id===id)!.data!.xrdCalibration!;onChange({...q,calibrationId:id,calibrationConditionsConfirmed:false,calibrationScope:calibrationScopeOf(r.request),settings:{...q.settings,instrument:[...r.coefficients]}})}
  }}/>
  {q.calibrationId&&<>
   {r&&<p className="analysis-note">{r.request.instrument} · {r.request.conditions} · λ = {r.request.wavelength} Å<br/>U = {r.coefficients[0]}, V = {r.coefficients[1]}, W = {r.coefficients[2]} °²</p>}
   <Check label={t('cal.match')} value={q.calibrationConditionsConfirmed===true&&!!r&&calibrationScopeMatches(q.calibrationScope,r.request)} onChange={calibrationConditionsConfirmed=>onChange({...q,calibrationConditionsConfirmed,...(calibrationConditionsConfirmed&&r?{calibrationScope:calibrationScopeOf(r.request)}:{})})}/>
   {r&&(q.settings.min_angle<r.range[0]||q.settings.max_angle>r.range[1])&&<button type="button" disabled={Math.max(r.range[0],q.settings.min_angle)>=Math.min(r.range[1],q.settings.max_angle)} onClick={()=>onChange({...q,settings:{...q.settings,min_angle:Math.max(r.range[0],q.settings.min_angle),max_angle:Math.min(r.range[1],q.settings.max_angle)}})}>{t('cal.limitRange')}</button>}
   <p className="analysis-note">{t('cal.linkHint')}</p>
  </>}
 </div>;
}
