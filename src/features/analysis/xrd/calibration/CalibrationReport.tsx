import {ContextHelp} from '../../../../app/controls';
import type {T} from '../../../../app/controls';
import './translations';
import './calibration.css';
import type {CalibrationResult} from './types';
export const calibrationNumber=(n:number)=>Number(n.toPrecision(8)).toString();
export function CalibrationReport({result:r,t}:{result:CalibrationResult;t:T}){
 return <div className="calibration-report">
  <p role="status" className={r.validation.passed?'analysis-note':'analysis-error'}>{t(r.validation.passed?'cal.passed':'cal.failed')}</p>
  <p className="analysis-note">{t('cal.limits')}</p>
  <dl className="analysis-summary"><dt>{t('cal.scope')}</dt><dd>{r.range.join(' — ')}</dd><dt>{t('cal.train')} / {t('cal.hold')}</dt><dd>{r.training_count} / {r.holdout_count}</dd><dt>{t('cal.rms')}</dt><dd title={String(r.validation.relative_rms*100)}>{calibrationNumber(r.validation.relative_rms*100)}</dd><dt>{t('cal.condition')}</dt><dd>{calibrationNumber(r.condition)}</dd><dt>{t('cal.standard')}</dt><dd>{r.request.standard}</dd><dt>{t('cal.instrument')}</dt><dd>{r.request.instrument}</dd><dt>{t('cal.conditions')}</dt><dd>{r.request.conditions}</dd></dl>
  <div className="calibration-table-wrap"><table aria-label={t('cal.coefficients')}><thead><tr><th>{t('cal.parameter')}</th><th>{t('cal.value')}</th><th>σ, °²</th></tr></thead><tbody>{['U','V','W'].map((key,i)=><tr key={key}><th>{key}</th><td title={String(r.coefficients[i])}>{calibrationNumber(r.coefficients[i])}</td><td title={r.covariance?String(Math.sqrt(r.covariance[i][i])):undefined}>{r.covariance?calibrationNumber(Math.sqrt(r.covariance[i][i])):'—'}</td></tr>)}</tbody></table></div>
  <ContextHelp label={t('cal.covariance')}><p>{t(r.covariance_model==='residual-estimate'?'cal.unknown':'cal.known')}</p><p>{t('cal.referenceHint')}</p>{r.covariance&&<div className="calibration-table-wrap"><table aria-label={t('cal.covariance')}><thead><tr><th></th>{['U','V','W'].map(k=><th key={k}>{k}</th>)}</tr></thead><tbody>{r.covariance.map((row,i)=><tr key={i}><th>{['U','V','W'][i]}</th>{row.map((v,j)=><td key={j} title={String(v)}>{calibrationNumber(v)}</td>)}</tr>)}</tbody></table></div>}</ContextHelp>
  <details><summary>{t('cal.holdouts')}</summary><div className="calibration-table-wrap"><table aria-label={t('cal.holdouts')}><thead><tr><th>2θ, °</th><th>{t('cal.residual')}</th><th>z</th></tr></thead><tbody>{r.rows.filter(row=>row.role==='holdout').map(row=><tr key={row.id}><td>{calibrationNumber(row.angle)}</td><td title={String(row.residual)}>{calibrationNumber(row.residual)}</td><td>{row.standardized===null?'—':calibrationNumber(row.standardized)}</td></tr>)}</tbody></table></div></details>
 </div>;
}
