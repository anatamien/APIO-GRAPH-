import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { translate } from '../../src/app/i18n';
import { addPairs } from '../../src/domain/model';
import { BroadeningPanel, parsePeakWindows } from '../../src/features/analysis/xrd/broadening/BroadeningPanel';
import { BroadeningReport } from '../../src/features/analysis/xrd/broadening/Report';
import type { BroadeningResult } from '../../src/features/analysis/xrd/broadening/types';
import { applyCalibration } from '../../src/features/analysis/xrd/calibration/operations';
import { calibrationFixture } from '../fixtures/xrdCalibration';

const rows = ['29 30 31 0', '35 36 37 1', '41 42 43 0', '47 48 49 1', '53 54 55 0'];
const grid = Array.from({ length: 521 }, (_, i) => ({ x: 29 + i / 20, y: 1 }));

describe('reviewing assigned isolated lines', () => {
    it('preserves order and resolves holdouts to zero-based indices, accepting decimal commas', () => {
        const input = [...rows];
        input[1] = '35\t36,05\t37\t1';
        const result = parsePeakWindows(input.join('\n'), grid);
        expect(result.heldOut).toEqual([1, 3]);
        expect(result.peaks[1]).toEqual({ center_deg: 36.05, range_deg: [35, 37] });
    });

    it.each(['31 36 37 1', '35 35 37 1', '35 36 37 2', '35 36 37', '35 36 36.95 1', '35 NaN 37 1'])(
        'rejects touching, malformed, undersampled or misassigned row %s', invalid => {
            const input = [...rows];
            input[1] = invalid;
            expect(() => parsePeakWindows(input.join('\n'), grid)).toThrow('XRD_BROADENING_WINDOW: 1');
        },
    );

    it('requires two interior held-out peaks with both endpoints in training', () => {
        for (const k of [0, 1, 4]) {
            const input = [...rows];
            input[k] = input[k].slice(0, -1) + (k === 1 ? '0' : '1');
            expect(() => parsePeakWindows(input.join('\n'), grid)).toThrow('XRD_BROADENING_SPLIT');
        }
    });

    it('offers only a valid independent calibration and never auto-applies it', () => {
        const f = calibrationFixture();
        const withCalibration = applyCalibration(f.project, f.project.series[0].id, f.parameters, f.result, 'Synthetic standard');
        const project = addPairs(withCalibration, grid, 'Synthetic scan');
        const sourceId = project.series.at(-1)!.id;
        const onApply = vi.fn();
        const render = (p: typeof project) => renderToStaticMarkup(createElement(BroadeningPanel, { project: p, sourceId, onApply }));
        expect(render(project)).toContain('Synthetic standard');
        expect(render({ ...project, calculations: project.calculations.map(c => ({ ...c, status: 'invalid' })) })).not.toContain('Synthetic standard');
        expect(onApply).not.toHaveBeenCalled();
    });
});

function report(): BroadeningResult {
    const { peaks, heldOut } = parsePeakWindows(rows.join('\n'), grid);
    const diagonal = (n: number) => Array.from({ length: n }, (_, i) => Array.from({ length: n }, (_, j) => i === j ? .0001 : 0));
    return {
        version: 1, engine_version: 'apio-xrd-broadening-1', method: 'lorentzian-size-strain-v1', phase_id: 'P',
        source_sha256: 'a'.repeat(64), calibration_source_sha256: 'b'.repeat(64),
        peaks: peaks.map(p => ({ ...p, lorentz_fwhm_deg: .12, conditional_variance_deg2: .00005,
            d_lorentz_d_gaussian_square: -1, area: 50, background: 30, voigt_fwhm_deg: .14, reduced_chi_square: 1 })),
        held_out: heldOut, size: { kind: 'lower-only', lower95_nominal: 500 },
        inverse_size_per_a: { kind: 'upper-only', upper95_nominal: .002 }, strain: { kind: 'upper-only', upper95_nominal: .001 },
        conditional_covariance: [[.00001, 0], [0, .00001]], calibration_covariance_deg2: diagonal(peaks.length),
        total_covariance_deg2: diagonal(peaks.length), held_covariance_deg2: diagonal(2), held_residual_deg: [.01, .01],
        scaled_condition: 3, training_chi_square: 1, training_degrees_of_freedom: 1, max_held_z: 1, notes: [],
    };
}

for (const language of ['ru', 'en'] as const) {
    it(`distinguishes nominal one-sided bounds from point estimates (${language})`, () => {
        const result = report(), t = translate(language);
        const render = () => renderToStaticMarkup(createElement(BroadeningReport, { result, t }));
        const bounds = render();
        expect(bounds).toContain('≥ 500');
        expect(bounds).toContain('≤ 0.001');
        expect(bounds.toLowerCase()).toContain(language === 'en' ? 'nominal' : 'номинальн');
        expect(bounds).not.toMatch(/±|Infinity|NaN|broadening\./);
        result.size = { kind: 'interior', angstrom: 340, interval95: [301, 392] };
        result.strain = { kind: 'interior', value: .0015, interval95: [.001, .002] };
        const estimates = render();
        expect(estimates).toContain('340');
        expect(estimates).toContain('301');
        expect(estimates).toContain('392');
        expect(estimates).not.toMatch(/≥|≤|±|Infinity|NaN|broadening\./);
    });
}
