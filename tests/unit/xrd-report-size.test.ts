import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it } from 'vitest';
import { translate } from '../../src/app/i18n';
import { XrdReport } from '../../src/features/analysis/xrd/XrdReport';
import { xrdData } from '../../src/features/analysis/xrd/operations';
import { xrdFixture } from '../fixtures/xrd';

it.each([['ru', 'Кажущийся D', 'Длина волны и геометрия не заменяют приборную калибровку'], ['en', 'Apparent D', 'Wavelength and geometry do not establish instrument calibration']] as const)(
    'labels apparent size and distinguishes scan settings from calibration (%s)',
    (lang, label, note) => {
        const data = xrdData(xrdFixture().result);
        const reopened = JSON.parse(JSON.stringify(data)) as typeof data;
        const render = (record: typeof data) => renderToStaticMarkup(createElement(XrdReport, { data: record, t: translate(lang) }));
        const html = render(reopened);
        expect(html).toContain(label);
        expect(html).toContain(note);
        expect(html).toContain('<dd>80</dd>');
        expect(html).toBe(render(data));
        expect(render({ ...data, phases: data.phases.map(p => ({ ...p, size_a: null })) })).not.toContain(label);
    },
);
