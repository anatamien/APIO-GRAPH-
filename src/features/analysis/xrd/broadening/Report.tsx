import type { T } from '../../../../app/controls';
import { calibrationNumber as fmt } from '../calibration/CalibrationReport';
import type { BroadeningResult } from './types';
import './translations';

/** One-sided limits deliberately have no central estimate or symmetric error. */
export function BroadeningReport({ result: r, t }: { result: BroadeningResult; t: T }) {
    const interval = ([lo, hi]: [number, number]) => `95% [${fmt(lo)}, ${fmt(hi)}]`;
    const nominal = t('broadening.nominal');
    const held = new Map(r.held_out.map((peak, i) => [peak, i]));
    const size = r.size.kind === 'interior'
        ? `${fmt(r.size.angstrom)} Å · ${interval(r.size.interval95)} Å`
        : `≥ ${fmt(r.size.lower95_nominal)} Å · ${nominal}`;
    const strain = r.strain.kind === 'interior'
        ? `${fmt(r.strain.value)} · ${interval(r.strain.interval95)}`
        : `≤ ${fmt(r.strain.upper95_nominal)} · ${nominal}`;

    return <section className="calibration-report" aria-label={t('xrd-broadening')}>
        <h3>{t('xrd-broadening')} · {r.phase_id}</h3>
        <dl className="analysis-summary">
            <dt>{t('broadening.size')}</dt><dd>{size}</dd>
            <dt>{t('broadening.strain')}</dt><dd>{strain}</dd>
            <dt>{t('broadening.chi')}</dt><dd>{fmt(r.training_chi_square)} / {r.training_degrees_of_freedom}</dd>
            <dt>{t('broadening.condition')}</dt><dd>{fmt(r.scaled_condition)}</dd>
            <dt>{t('broadening.z')}</dt><dd>{fmt(r.max_held_z)}</dd>
        </dl>
        <p className="analysis-note">{t('broadening.model')}</p>
        {(r.size.kind === 'lower-only' || r.strain.kind === 'upper-only') &&
            <p className="analysis-note">{t('broadening.limit')}</p>}
        <details>
            <summary>{t('broadening.lines')} ({r.peaks.length})</summary>
            <div className="calibration-table-wrap calibration-row-picker">
                <table aria-label={t('broadening.lines')}>
                    <thead><tr><th>#</th><th>2θ, °</th><th>{t('broadening.role')}</th><th>L, °</th><th>σ(L), °</th><th>z</th></tr></thead>
                    <tbody>{r.peaks.map((peak, i) => {
                        const j = held.get(i);
                        return <tr key={i}>
                            <th scope="row">{i + 1}</th><td>{fmt(peak.center_deg)}</td>
                            <td>{t(j === undefined ? 'broadening.training' : 'broadening.holdout')}</td>
                            <td>{fmt(peak.lorentz_fwhm_deg)}</td>
                            <td>{fmt(Math.sqrt(r.total_covariance_deg2[i][i]))}</td>
                            <td>{j === undefined ? '—' : fmt(r.held_residual_deg[j] / Math.sqrt(r.held_covariance_deg2[j][j]))}</td>
                        </tr>;
                    })}</tbody>
                </table>
            </div>
            <p className="analysis-note">{t('broadening.widths')}</p>
        </details>
    </section>;
}
