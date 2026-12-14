import { createElement, type ComponentProps } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { translate } from '../../src/app/i18n';
import { RmrslnReplayPreview } from '../../src/features/analysis/xrd/rmrsln/ReplayPreview';

type Props = ComponentProps<typeof RmrslnReplayPreview>;
const example: Props = {
    xDeg: [10, 11, 14], archivedPeaks: [0, 3, 0], projected: [0, 2, 0],
    weightedRelPct: .003125, outsideEtaRows: 0, negativePoints: 0, t: translate('en'),
};
const render = (patch: Partial<Props> = {}) => renderToStaticMarkup(createElement(RmrslnReplayPreview, { ...example, ...patch }));
const paths = (html: string) => Array.from(html.matchAll(/<path [^>]*\bd="([^"]+)"/g),
    m => m[1].split(/[ML]/).slice(1).map(pair => pair.split(',').map(Number)));

describe('read-only WPD peak comparison', () => {
    it('uses the original (nonuniform) degree grid and a common intensity scale', () => {
        const html = render();
        expect(html).toContain('aria-label="Archived WPD peaks"');
        expect(html).toContain('role="img"');
        expect(html).toContain('aria-label="Archived and replayed peaks"');
        expect(html).toContain('2θ (°)');
        expect(html).toContain('Weighted relative discrepancy');
        expect(html).toContain('0.003125%');
        expect(html).toContain('stroke-dasharray=');
        expect(html).not.toMatch(/<button|<input|<a |Rwp|role="note"|NaN|Infinity|rmrs\.replay\./);
        const [archive, replay] = paths(html);
        expect(archive).toHaveLength(3);
        expect(replay).toHaveLength(3);
        expect(archive[1][0] - archive[0][0]).toBeCloseTo((archive[2][0] - archive[0][0]) / 4);
        expect(archive[1][0]).toBe(replay[1][0]);
        expect(archive[0][1]).toBe(replay[0][1]);
        expect(archive[1][1]).toBeLessThan(replay[1][1]);
    });

    it.each(['ru', 'en'] as const)('reports out-of-domain η, negative terms and negative sums separately (%s)', language => {
        const t = translate(language);
        const html = render({ t, outsideEtaRows: 2, negativePoints: 1, negativeLineTerms: 7, projected: [0, 2, -1] });
        expect(html).toContain('role="note"');
        expect(html).toContain(t('rmrs.replay.scope'));
        expect(html).toContain(t('rmrs.replay.eta') + ': 2');
        expect(html).toContain(t('rmrs.replay.negatives') + ': 1');
        expect(html).toContain(t('rmrs.replay.terms') + ': 7');
        expect(html).not.toMatch(/rmrs\.replay\.|NaN|Infinity/);
        const [archive, replay] = paths(html);
        expect(replay[2][1]).toBeGreaterThan(archive[2][1]);
    });

    it('warns about negative line terms even when the final sum is nonnegative', () => {
        const html = render({ outsideEtaRows: 1, negativeLineTerms: 5 });
        expect(html).toContain('role="note"');
        expect(html).toContain(example.t('rmrs.replay.terms') + ': 5');
        expect(html).not.toContain(example.t('rmrs.replay.negatives') + ': 5');
    });

    it('preserves both interior extrema on each curve with a bounded SVG for 200,000 points', () => {
        const n = 200000;
        const xDeg = Float64Array.from({ length: n }, (_, i) => 10 + i / 2000);
        const archivedPeaks = new Float64Array(n), projected = new Float64Array(n);
        archivedPeaks[12345] = 1000;
        archivedPeaks[12346] = -250;
        projected[12341] = -500;
        projected[12342] = 500;
        const html = render({ xDeg, archivedPeaks, projected, negativePoints: 1, outsideEtaRows: 1 });
        expect(html).toContain('200000');
        expect(html).toContain('16.1725°');
        expect(html).toContain(example.t('rmrs.replay.sampled'));
        const curves = paths(html);
        expect(curves).toHaveLength(2);
        for (const curve of curves) {
            expect(curve.length).toBeLessThanOrEqual(2048);
            expect(curve.every(([x, y], i) => Number.isFinite(y) && (!i || x >= curve[i - 1][0]))).toBe(true);
        }
        const heights = curves.map(curve => curve.map(([, y]) => y));
        const top = Math.min(...heights[0]), bottom = Math.max(...heights[1]);
        expect(top).toBeLessThan(bottom);
        expect(Math.max(...heights[0])).toBeCloseTo(top + (bottom - top) * 5 / 6, 1);
        expect(Math.min(...heights[1])).toBeCloseTo(top + (bottom - top) / 3, 1);
        expect(archivedPeaks[12346]).toBe(-250);
        expect(projected[12341]).toBe(-500);
    });

    it('does not draw a misleading comparison when the grid or summary is inconsistent', () => {
        for (const patch of [{ xDeg: [10, 10, 14] }, { projected: [2] }, { weightedRelPct: NaN }, { projected: [0, Infinity, 1] }]) {
            const html = render(patch);
            expect(html).toContain('role="alert"');
            expect(html).not.toMatch(/<svg|NaN|Infinity/);
        }
    });
});
