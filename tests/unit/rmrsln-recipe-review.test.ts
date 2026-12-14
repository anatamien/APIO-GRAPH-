import { createElement, type ComponentProps } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { translate } from '../../src/app/i18n';
import { RmrslnRecipeReview } from '../../src/features/analysis/xrd/rmrsln/RecipeReview';

type Props = ComponentProps<typeof RmrslnRecipeReview>;

function renderReview(overrides: Partial<Props> = {}) {
    const onApply = vi.fn();
    const html = renderToStaticMarkup(createElement(RmrslnRecipeReview, {
        status: 'ready', issueKeys: [], disabled: false, onApply, t: translate('en'),
        details: [
            { labelKey: 'rmrs.recipe.range', value: '10–70' },
            { labelKey: 'rmrs.recipe.wavelength', value: '1.5406' },
        ],
        ...overrides,
    }));
    expect(onApply).not.toHaveBeenCalled();
    return html;
}

describe('Rigaku to APIO draft review', () => {
    it('previews the supplied values and requires an explicit non-submit action', () => {
        const html = renderReview();
        expect(html).toContain('Measured range, °');
        expect(html).toContain('10–70');
        expect(html).toContain('Wavelength, Å');
        expect(html).toContain('1.5406');
        expect(html).toContain('WPPF');
        expect(html).toContain('phase fractions');
        expect(html).toContain('unsaved settings');
        expect(html).toMatch(/<button[^>]*type="button"[^>]*>Use as APIO draft<\/button>/);
        expect(html).not.toMatch(/disabled|<input|<select|rmrs\.recipe\./);
    });

    it('requires manual review without inventing a missing wavelength or enabling a busy action', () => {
        const t = translate('ru');
        const html = renderReview({
            status: 'review', t, disabled: true,
            issueKeys: ['rmrs.recipe.issue.confirmAxis', 'rmrs.recipe.issue.wavelength', 'rmrs.recipe.issue.sigma'],
            details: [{ labelKey: 'rmrs.recipe.weights', value: t('rmrs.recipe.counting') }],
        });
        expect(html).toContain('2θ');
        expect(html).toContain('длину волны');
        expect(html).toContain('σ');
        expect(html).toContain('1 / max(I, 1)');
        expect(html).toMatch(/<button[^>]*disabled[^>]*>Использовать как черновик APIO<\/button>/);
        expect(html).not.toMatch(/1\.5406|<dt>Длина волны|rmrs\.recipe\./);
    });

    for (const language of ['ru', 'en'] as const) {
        it(`requires a manual radiation choice for unsupported spectra (${language})`, () => {
            const t = translate(language);
            const html = renderReview({
                status: 'review', t, issueKeys: ['rmrs.recipe.issue.spectrum'],
                details: [{ labelKey: 'rmrs.recipe.weights', value: t('rmrs.recipe.uncertainty') }],
            });
            expect(html).toContain(language === 'en' ? 'No components are discarded' : 'Компоненты не отбрасываются');
            expect(html).toContain('1 / σ²');
            expect(html).toContain(t('rmrs.recipe.apply'));
            expect(html).not.toContain(t('rmrs.recipe.wavelength'));
            expect(html).not.toMatch(/disabled|rmrs\.recipe\./);
        });

        it(`explains blockers without an apply action (${language})`, () => {
            const t = translate(language);
            const issues = ['source', 'processed', 'axis', 'grid', 'intensity', 'units'];
            const issueKeys = issues.map(issue => `rmrs.recipe.issue.${issue}`);
            const html = renderReview({ status: 'blocked', details: [], issueKeys, t });
            for (const key of issueKeys) expect(html).toContain(t(key));
            expect(html).not.toMatch(/<button|<dl|rmrs\.recipe\./);
            expect(t('RMRS_ARCHIVE_NOT_MEASUREMENT')).not.toBe('RMRS_ARCHIVE_NOT_MEASUREMENT');
        });
    }
});
