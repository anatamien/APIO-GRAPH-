import {useMemo} from 'react';
import type {XrdRefinementReport} from './types';
import {parameterLabel} from './RefinementControls';
export function RefinementReport({report:r,t}:{report:XrdRefinementReport;t:(k:string)=>string}){
 const fmt=(v:number)=>Number(v.toPrecision(7)).toString();
 const correlations=useMemo(()=>{
  const pairs:{a:string;b:string;value:number}[]=[];
  for(let i=0;i<r.independent_ids.length;i++)for(let j=0;j<i;j++){const value=r.correlations?.[i]?.[j];if(value!==undefined&&Math.abs(value)>=.9)pairs.push({a:r.independent_ids[i],b:r.independent_ids[j],value})}
  return pairs.sort((a,b)=>Math.abs(b.value)-Math.abs(a.value)).slice(0,20);
 },[r]);
 const name=(id:string)=>r.parameters.find(p=>p.id===id)?.label??id;
 return <details className="control-section xrd-refinement-report" open><summary>{t('xrd.controlledReport')}</summary>
  <dl className="analysis-summary"><dt>{t('xrd.stopReason')}</dt><dd>{t(`xrd.stop.${r.stop}`)}</dd><dt>{t('xrd.independentRank')}</dt><dd>{r.rank} / {r.independent_ids.length}</dd><dt>{t('xrd.iterations')}</dt><dd>{r.iterations}</dd></dl>
  {(r.stop==='stalled'||r.stop==='iteration-limit')&&<p className="analysis-note" role="status">{t('xrd.unfinishedRefinement')}</p>}
  {r.rank<r.independent_ids.length&&<p className="analysis-note" role="status">{t('xrd.singularRefinement')}</p>}
  {r.parameters.some(p=>p.at_bound)&&<p className="analysis-note" role="status">{t('xrd.boundaryRefinement')}</p>}
  <details className="control-section"><summary>{t('xrd.parameterValues')}</summary><div className="table-scroll"><table><thead><tr><th>{t('xrd.parameter')}</th><th>{t('value')}</th><th>{t('xrd.parameterMode')}</th></tr></thead><tbody>{r.parameters.map(p=><tr key={p.id}><td title={p.label}>{parameterLabel(p,t)}</td><td>{fmt(p.value)}{p.at_bound?' *':''}</td><td>{t(`xrd.${p.state}`)}</td></tr>)}</tbody></table></div></details>
  {correlations.length>0&&<details className="control-section"><summary>{t('xrd.correlations')}</summary>{correlations.map(({a,b,value})=><p className="analysis-note" key={`${a}/${b}`}>{name(a)} · {name(b)}: {fmt(value)}</p>)}</details>}
  <details className="control-section"><summary>{t('xrd.reproducibility')}</summary><dl className="analysis-summary"><dt>{t('xrd.method')}</dt><dd>{r.algorithm}</dd><dt>{t('xrd.warmStart')}</dt><dd>{r.warm_start}</dd><dt>{t('xrd.evaluations')}</dt><dd>{r.evaluations}</dd><dt>{t('xrd.condition')}</dt><dd>{r.condition===null?'—':fmt(r.condition)}</dd><dt>{t('xrd.objective')}</dt><dd>{fmt(r.objective_sse)}</dd><dt>{t('xrd.observationSse')}</dt><dd>{fmt(r.observation_sse)}</dd></dl></details>
  <p className="analysis-note">{t('xrd.constrainedUncertainty')}</p>
 </details>;
}
