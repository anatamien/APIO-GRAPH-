import { useMemo, useState } from 'react';
import type { RmrslnRecord } from './types';
import './translations';
import './rmrsln.css';
export function RmrslnReport({ record, t }: {
    record: RmrslnRecord;
    t: (key: string) => string;
}) {
    const [query, setQuery] = useState(''), [page, setPage] = useState(0);
    const rows = useMemo(() => Object.entries(record.settings).filter(([k, v]) => `${k} ${v}`.toLocaleLowerCase().includes(query.toLocaleLowerCase())), [record.settings, query]);
    const current = Math.min(page, Math.max(0, Math.ceil(rows.length / 40) - 1));
    return <section className="rmrsln-report" aria-label={t('rmrs.report')}>
  <h3>{t('rmrs.report')}</h3><p className="analysis-note">{t('rmrs.archiveHint')}</p>
  <dl><dt>{t('rmrs.branch')}</dt><dd>{record.branchName} · {record.branchId}</dd><dt>{t('points')}</dt><dd>{record.pointCount}</dd><dt>SHA256</dt><dd className="rmrsln-hash">{record.archiveSHA256}</dd></dl>
  {record.sigmaStored && <p className="analysis-note">{t('rmrs.sigma')}</p>}
  {record.report.filter(r => r.path.startsWith('MeasuredProfile/') && r.status !== 'exact').map(r => <p key={r.path} className="analysis-note">{t(r.detail)}</p>)}
  <details><summary>{t('rmrs.transfer')}</summary><ul>{record.report.map((r, i) => <li key={i}><strong>{r.path}</strong> · {t(`rmrs.${r.status}`)}<p>{t(r.detail)}</p></li>)}</ul></details>
  <details><summary>{t('rmrs.parameters')} · {Object.keys(record.settings).length}</summary>
   <label className="rmrsln-search">{t('rmrs.search')}<input value={query} onChange={e => { setQuery(e.target.value); setPage(0); }}/></label>
   <div className="rmrsln-properties"><table><thead><tr><th>{t('parameter')}</th><th>{t('value')}</th></tr></thead><tbody>{rows.slice(current * 40, (current + 1) * 40).map(([k, v]) => <tr key={k}><td>{k}</td><td>{v}</td></tr>)}</tbody></table></div>
   <div className="rmrsln-pages"><button disabled={!current} onClick={() => setPage(current - 1)} aria-label={t('rmrs.previous')} title={t('rmrs.previous')}>‹</button><span>{current + 1} / {Math.max(1, Math.ceil(rows.length / 40))}</span><button disabled={(current + 1) * 40 >= rows.length} onClick={() => setPage(current + 1)} aria-label={t('rmrs.next')} title={t('rmrs.next')}>›</button></div>
  </details>
 </section>;
}
