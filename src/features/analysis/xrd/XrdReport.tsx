import {useState} from 'react';
import type {XrdData} from './types';
import './translations';
import {addTranslations} from '../../../app/i18n';
import {RefinementReport} from './RefinementReport';
import {DecompositionReport} from './DecompositionReport';
addTranslations({'xrd.inactivePhase':['Нет вклада в этой подгонке','No contribution in this fit']});
export function XrdReport({data,t}:{data:XrdData;t:(k:string)=>string}){
 const [page,setPage]=useState(0),reflections=data.wpd?.reflections??[],pages=Math.max(1,Math.ceil(reflections.length/50)),at=Math.min(page,pages-1),fmt=(v:number|null)=>v===null?'—':Number(v.toPrecision(6)).toString(),value=(v:number,sigma:number|null)=>fmt(v)+(sigma===null?'':` ± ${fmt(sigma)}`);
 if(data.decomposition)return <DecompositionReport data={data} t={t}/>;
 return <div className="xrd-report"><h3>{t('xrd.results')}</h3><dl className="analysis-summary"><dt>{t('rwp')}</dt><dd>{fmt(data.rwp_pct)}</dd>{data.wpd&&<><dt>{t('wpdRwp')}</dt><dd>{fmt(data.wpd.rwp_pct)}</dd></>}</dl>
  {data.exclusions&&<dl className="analysis-summary"><dt>{t('xrd.includedCount')}</dt><dd>{data.exclusions.included_count}</dd><dt>{t('xrd.excludedCount')}</dt><dd>{data.exclusions.excluded_count}</dd></dl>}
  {data.refinement&&<RefinementReport report={data.refinement} t={t}/>}
  {data.phases.map((p,i)=><details className="control-section" key={i} open={data.phases.length===1}><summary>{p.name}{p.active===false?` · ${t('xrd.inactivePhase')}`:''}</summary><dl className="analysis-summary"><dt>{t('xrd.fraction')}</dt><dd>{value(p.weight_pct,p.weight_sigma_pp)}</dd>{(['a','b','c','alpha','beta','gamma'] as const).map((key,j)=><div key={key} style={{display:'contents'}}><dt>{['a','b','c','α','β','γ'][j]}{j<3?', Å':', °'}</dt><dd>{value(p.cell[key],p.cell_sigma[j])}</dd></div>)}<dt>{t('xrd.volume')}</dt><dd>{fmt(p.volume_a3)}</dd>{p.size_a!==null&&<><dt>{t('xrd.apparent')}</dt><dd>{value(p.size_a,p.size_sigma_a)}</dd></>}</dl>{p.cif_diagnostics.map((n,j)=><p key={j} className="analysis-note">{n}</p>)}</details>)}
  {data.composition_sensitive&&<p className="analysis-note" role="status">{t('xrd.sensitive')}</p>}
  <p className="analysis-note">{t('xrd.limits')} {t(data.engine_version==='apio-xrd-5'?'xrd.splitSizeUnavailable':'xrd.sizeHint')}</p>
  {data.notes.length>0&&<details className="control-section"><summary>{t('xrd.notes')}</summary>{data.notes.map((note,i)=><p key={i} className="analysis-note">{note.startsWith("XRD_FCJ_MODEL:")?t("fcj.profileHint"):note.startsWith("XRD_SPLIT_VOIGT_MODEL:")?t('xrd.profileSplitHint'):note.startsWith("XRD_VOIGT_MODEL:")?t("xrd.profileResultHint"):note}</p>)}</details>}
  {data.wpd&&<details className="control-section"><summary>{t('xrd.reflections')} ({reflections.length})</summary><div className="table-scroll" style={{overflow:'auto'}}><table><thead><tr>{['xrd.phase','hkl','xrd.location','xrd.area','xrd.width'].map(k=><th key={k}>{k==='hkl'?k:t(k)}</th>)}</tr></thead><tbody>{reflections.slice(at*50,at*50+50).map((r,i)=><tr key={i}><td>{data.wpd!.phases[r.phase]?.name??r.phase+1}</td><td>{r.hkl.join(' ')}</td><td>{fmt(r.two_theta_deg)}</td><td>{fmt(r.integrated_intensity)}</td><td>{fmt(r.fwhm_deg)}</td></tr>)}</tbody></table></div><div className="analysis-actions"><button disabled={at===0} onClick={()=>setPage(at-1)}>{t('xrd.previous')}</button><span>{at+1} / {pages}</span><button disabled={at+1>=pages} onClick={()=>setPage(at+1)}>{t('xrd.next')}</button></div></details>}
 </div>;
}
