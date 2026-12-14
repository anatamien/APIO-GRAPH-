import { useMemo } from 'react';
import './replayPreviewTranslations';
import './replayPreview.css';

type Values = ArrayLike<number>;
export type RmrslnReplayPreviewProps = {
    xDeg: Values;
    archivedPeaks: Values;
    projected: Values;
    weightedRelPct: number;
    outsideEtaRows: number;
    negativePoints: number;
    negativeLineTerms?: number;
    t: (key: string) => string;
};

const format = (v: number) => String(Number(v.toPrecision(7)));
const count = (v: number) => Number.isSafeInteger(v) && v >= 0;

// Only the SVG is reduced. Each curve keeps its own first, low, high and
// last samples per bucket, in original order on the same angular grid.
function plot(x: Values, archive: Values, replay: Values) {
    const n = x.length;
    if (!count(n) || !n || n > 200000 || archive.length !== n || replay.length !== n) return;
    let low = 0, high = 0, maxError = 0, worst = 0, negative = 0;
    for (let i = 0; i < n; i++) {
        const a = archive[i], b = replay[i], delta = Math.abs(b - a);
        if (!(x[i] >= 0 && x[i] < 180) || (i && x[i] <= x[i - 1]) || !Number.isFinite(delta)) return;
        low = Math.min(low, a, b);
        high = Math.max(high, a, b);
        if (b < 0) negative++;
        if (delta > maxError) { maxError = delta; worst = i; }
    }

    const span = high - low, width = x[n - 1] - x[0];
    if (!Number.isFinite(span) || !span) return;
    const y = (v: number) => 4 + 128 * ((high - v) / span);
    const step = Math.ceil(n / 512);
    function path(values: Values) {
        const vertices: string[] = [];
        for (let start = 0; start < n; start += step) {
            const last = Math.min(start + step, n) - 1;
            let min = start, max = start;
            for (let i = start + 1; i <= last; i++) {
                if (values[i] < values[min]) min = i;
                if (values[i] > values[max]) max = i;
            }
            for (const i of new Set([start, Math.min(min, max), Math.max(min, max), last])) {
                const px = width ? 320 * ((x[i] - x[0]) / width) : 160;
                vertices.push(px.toFixed(3) + ',' + y(values[i]).toFixed(3));
            }
        }
        if (n === 1) vertices.push(vertices[0]);
        return 'M' + vertices.join('L');
    }
    const archived = path(archive), projected = path(replay);
    return { n, low, high, zero: y(0), negative, maxError, angle: x[worst], archived, projected, sampled: step > 1 };
}

export function RmrslnReplayPreview({ xDeg, archivedPeaks, projected, weightedRelPct, outsideEtaRows,
    negativePoints, negativeLineTerms = 0, t }: RmrslnReplayPreviewProps) {
    const chart = useMemo(() => plot(xDeg, archivedPeaks, projected), [xDeg, archivedPeaks, projected]);
    if (!chart || !Number.isFinite(weightedRelPct) || weightedRelPct < 0 || !count(outsideEtaRows) ||
        !count(negativeLineTerms) || chart.negative !== negativePoints) {
        return <p className="analysis-error" role="alert">{t('rmrs.replay.invalid')}</p>;
    }
    const title = t('rmrs.replay.title');
    const chartName = t('rmrs.replay.chart');
    const range = format(xDeg[0]) + '°' + (chart.n > 1 ? ' … ' + format(xDeg[chart.n - 1]) + '°' : '');
    return <section className="rmrsln-replay" aria-label={title}>
        <h3>{title}</h3>
        <p className="analysis-note">{t('rmrs.replay.scope')}</p>
        <p>{t('rmrs.replay.metric')}: <strong>{format(weightedRelPct)}%</strong></p>
        <p className="analysis-note">{t('rmrs.replay.grid')}: {chart.n} · {t('rmrs.replay.weight')}</p>
        <figure>
            <figcaption className="rmrsln-replay-legend">
                <span>{t('rmrs.replay.archived')}</span>
                <span>{t('rmrs.replay.projected')}</span>
            </figcaption>
            <div className="rmrsln-replay-plot">
                <div className="rmrsln-replay-scale"><span>{format(chart.high)}</span><span>{format(chart.low)}</span></div>
                <svg role="img" aria-label={chartName} viewBox="0 0 320 136" preserveAspectRatio="none">
                    <title>{chartName}</title>
                    <desc>2θ: {range}. {t('rmrs.replay.intensity')}: {format(chart.low)} … {format(chart.high)}.</desc>
                    <line x1="0" x2="320" y1={chart.zero} y2={chart.zero} stroke="var(--line)"/>
                    <path d={chart.archived} stroke="var(--text)" strokeWidth="1.25" vectorEffect="non-scaling-stroke"/>
                    <path d={chart.projected} stroke="var(--accent)" strokeWidth="2" strokeDasharray="5 3" vectorEffect="non-scaling-stroke"/>
                </svg>
                <div className="rmrsln-replay-angles">
                    <span>{format(xDeg[0])}</span><span>2θ (°)</span>
                    <span>{chart.n > 1 ? format(xDeg[chart.n - 1]) : ''}</span>
                </div>
            </div>
        </figure>
        {chart.maxError > 0 && <p>{t('rmrs.replay.maximum')}: {format(chart.maxError)} · 2θ = {format(chart.angle)}°</p>}
        {chart.sampled && <p className="analysis-note">{t('rmrs.replay.sampled')}</p>}
        {(outsideEtaRows > 0 || negativePoints > 0 || negativeLineTerms > 0) && <div role="note">
            <p>{t('rmrs.replay.signed')}</p>
            {outsideEtaRows > 0 && <p>{t('rmrs.replay.eta')}: {outsideEtaRows}</p>}
            {negativeLineTerms > 0 && <p>{t('rmrs.replay.terms')}: {negativeLineTerms}</p>}
            <p>{t('rmrs.replay.negatives')}: {negativePoints}</p>
        </div>}
    </section>;
}
