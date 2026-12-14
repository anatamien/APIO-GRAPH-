import {useState} from 'react';
import type {XrdData} from './types';
import './decompositionTranslations';
import './decompositionReport.css';

export function DecompositionReport({data,t}:{data:XrdData;t:(key:string)=>string}){
 const [page,setPage]=useState(0),d=data.decomposition!,pages=Math.max(1,Math.ceil(d.groups.length/50)),at=Math.min(page,pages-1),fmt=(v:number|null)=>v===null?'—':Number(v.toPrecision(6)).toString();
 const large=data.engine_version==='apio-xrd-9'||data.engine_version==='apio-xrd-10',unavailable=t('decomposition.notEvaluated');
 const exactOverlaps=data.engine_version==='apio-xrd-10'&&d.notes.some(n=>n.startsWith('Fixed sharing exact overlaps:'));
 const phaseName=(id:string)=>d.phases.find(p=>p.id===id)?.name??id;
 const groupName=(id:string)=>{const group=d.groups.find(g=>g.id===id);return group?`${phaseName(group.phase_id)} · ${group.hkls.map(hkl=>hkl.join(' ')).join(' / ')}`:id};
 return <div className="xrd-report xrd-decomposition-report"><h3>{t('decomposition.results')} · {large?t(d.method==='pawley'?'decomposition.largeFixed':'decomposition.largeFixedLeBail'):d.method==='pawley'?'Pawley':'Le Bail'}</h3>
  <dl className="analysis-summary decomposition-key-metrics"><dt>{t('decomposition.rwp')}</dt><dd>{fmt(data.rwp_pct)}</dd><dt>{t('decomposition.stop')}</dt><dd>{t('decomposition.stop.'+d.stop)}</dd><dt>{t('decomposition.groups')}</dt><dd>{d.groups.length}</dd></dl>
  <p className="analysis-note">{t('decomposition.briefScope')}</p>
  <details className="control-section"><summary>{t('decomposition.fitDetails')}</summary><dl className="analysis-summary"><dt>{t('decomposition.zero')}</dt><dd>{fmt(data.zero_shift_deg)}</dd><dt>{t('decomposition.gaussian')}</dt><dd>{fmt(d.gaussian_fwhm_deg)}</dd><dt>{t('decomposition.lorentzian')}</dt><dd>{fmt(d.lorentzian_fwhm_deg)}</dd><dt>{t('decomposition.iterations')}</dt><dd>{d.iterations}</dd><dt>{t('decomposition.evaluations')}</dt><dd>{d.evaluations}</dd>
   <dt>{t(large?'decomposition.intensityRank':'decomposition.rank')}</dt><dd>{large?unavailable:`${d.intensity_rank} / ${d.groups.length}`}</dd>
   <dt>{t('decomposition.condition')}</dt><dd>{large?unavailable:fmt(d.intensity_condition)}</dd>
   {large&&<><dt>{t('decomposition.correlations')}</dt><dd>{unavailable}</dd></>}
  </dl>
  {data.exclusions&&<dl className="analysis-summary"><dt>{t('xrd.includedCount')}</dt><dd>{data.exclusions.included_count}</dd><dt>{t('xrd.excludedCount')}</dt><dd>{data.exclusions.excluded_count}</dd></dl>}
  <p className="analysis-note">{t('decomposition.backgroundHint')}</p><p className="analysis-note">{t('decomposition.limits')}</p></details>
  {(d.stop==='iteration-limit'||d.stop==='stalled')&&<p className="analysis-note" role="status">{t('decomposition.notConverged')}</p>}
  {large&&d.method==='le-bail'&&d.stop==='iteration-limit'&&<p className="analysis-note">{t('decomposition.sharingLimit')}</p>}
  {d.phases.map(p=><details key={p.id} className="control-section"><summary>{p.name} · {p.space_group}</summary><dl className="analysis-summary">{(['a','b','c','alpha','beta','gamma'] as const).map((key,j)=><div key={key} style={{display:'contents'}}><dt>{['a','b','c','α','β','γ'][j]}{j<3?', Å':', °'}</dt><dd>{fmt(p.cell[key])}</dd></div>)}</dl>{p.diagnostics.map((note,i)=><p key={i} className="analysis-note">{note === "Atomic sites are parsed only for CIF validation; no atomic F², occupancies or intensity pruning enter decomposition." ? t('decomposition.atomicSiteNote') : note}</p>)}</details>)}
  <details className="control-section"><summary>{t('decomposition.intensities')} ({d.groups.length})</summary>
   <details className="decomposition-table-help"><summary>{t('decomposition.tableHelp')}</summary>{large?<p className="analysis-note">{t('decomposition.largeOverlap')}</p>:<>
    <p className="analysis-note">{t('decomposition.overlapHint')}</p><p className="analysis-note">{t(d.method==='le-bail'?'decomposition.leBailUncertainty':'decomposition.pawleyUncertainty')}</p>
   </>}
   {exactOverlaps&&<p className="analysis-note">{t('decomposition.overlapFlagHint')}</p>}</details>
   <div className="table-scroll decomposition-intensity-table" tabIndex={0} role="region" aria-label={t('decomposition.intensities')}><table><thead><tr>{['xrd.phase','hkl','xrd.location','decomposition.area','decomposition.sigma',exactOverlaps?'decomposition.overlapFlag':large?'decomposition.merged':'decomposition.inseparable'].map(k=><th key={k}>{k==='hkl'?k:t(k)}</th>)}</tr></thead><tbody>{d.groups.slice(at*50,at*50+50).map(g=><tr key={g.id}><td>{phaseName(g.phase_id)}</td><td>{g.hkls.map(hkl=>hkl.join(' ')).join(' / ')}</td><td>{fmt(g.two_theta_deg)}</td><td>{fmt(g.integrated_intensity)}</td><td>{large?unavailable:fmt(g.sigma)}</td><td>{t(g.inseparable?'decomposition.yes':'decomposition.no')}</td></tr>)}</tbody></table></div>
   <div className="analysis-actions"><button disabled={at===0} onClick={()=>setPage(at-1)}>{t('xrd.previous')}</button><span>{at+1} / {pages}</span><button disabled={at+1>=pages} onClick={()=>setPage(at+1)}>{t('xrd.next')}</button></div>
  </details>
  {d.correlations&&d.correlations.length>0&&<details className="control-section"><summary>{t('decomposition.correlations')} ({d.correlations.length})</summary><div className="table-scroll" style={{overflow:'auto'}}><table><thead><tr><th>{t('decomposition.first')}</th><th>{t('decomposition.second')}</th><th>r</th></tr></thead><tbody>{d.correlations.map((c,i)=><tr key={i}><td>{groupName(c.first)}</td><td>{groupName(c.second)}</td><td>{fmt(c.value)}</td></tr>)}</tbody></table></div></details>}
  {(d.notes.length>0||data.notes.length>0)&&<details className="control-section"><summary>{t('xrd.notes')}</summary>{[...new Set([...d.notes,...data.notes])].map((note,i)=><p key={i} className="analysis-note">{note}</p>)}</details>}
 </div>;
}
