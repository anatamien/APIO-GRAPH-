import { createElement, type ComponentProps } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { translate } from '../../src/app/i18n';
import { SpectrumControls } from '../../src/features/analysis/xrd/SpectrumControls';

type Props = ComponentProps<typeof SpectrumControls>;
const lines = [
    { wavelength_a: 1.6, relative_intensity: 100 },
    { wavelength_a: 1.54, relative_intensity: 35.25 },
    { wavelength_a: 1.55, relative_intensity: 8 },
    { wavelength_a: 1.57, relative_intensity: 2 },
    { wavelength_a: 1.58, relative_intensity: 0.0007 },
];

function render(overrides: Partial<Props> = {}) {
    const onChange = vi.fn();
    const html = renderToStaticMarkup(createElement(SpectrumControls, {
        lines, onChange, t: translate('en'), ...overrides,
    }));
    expect(onChange).not.toHaveBeenCalled();
    return html;
}

describe('manual discrete XRD spectrum', () => {
    it('shows all five lines in source order without normalizing their weights', () => {
        const html = render();
        expect([...html.matchAll(/<input[^>]*value="([^"]+)"/g)].map(m => Number(m[1])))
            .toEqual(lines.flatMap(l => [l.wavelength_a, l.relative_intensity]));
        expect(html).toContain('aria-label="Wavelength 1, Å"');
        expect(html).toContain('aria-label="Relative intensity 5"');
        expect(html).toContain('min="0.1" max="5"');
        expect(html).toContain(`min="${Number.MIN_VALUE}"`);
        expect(html).toMatch(/<button[^>]*disabled[^>]*>Add line<\/button>/);
        expect(html).toContain('Remove line 5');
        expect(html).toContain('FWHM');
        expect(html).not.toContain('role="alert"');
    });

    it('keeps at least one line and localizes the edit controls', () => {
        const html = render({ lines: lines.slice(0, 1), t: translate('ru') });
        expect(html).toContain('Длина волны 1, Å');
        expect(html).toContain('Относительная интенсивность 1');
        expect(html).toMatch(/<button[^>]*disabled[^>]*>Удалить линию 1<\/button>/);
        expect(html).toContain('Добавить линию');
        expect(html).not.toContain('xrd.spectrum.');
    });

    it('disables the whole editor while the parent is busy', () => {
        expect(render({ disabled: true })).toMatch(/<fieldset[^>]*disabled/);
    });

    it.each([
        { wavelength_a: 0, relative_intensity: 1 },
        { wavelength_a: 5.01, relative_intensity: 1 },
        { wavelength_a: 1.6, relative_intensity: 1 },
        { wavelength_a: 1.7, relative_intensity: 0 },
        { wavelength_a: 1.7, relative_intensity: Infinity },
        { wavelength_a: 1.7, relative_intensity: Number.MIN_VALUE },
    ])('flags unassigned, duplicate and invalid entries: %j', line => {
        const html = render({ lines: [lines[0], line] });
        expect(html).toContain('role="alert"');
    });
});
