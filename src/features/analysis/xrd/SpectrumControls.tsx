import { useState } from 'react';
import { NumberField, type T } from '../../../app/controls';
import type { XrdRadiationLine as Line } from './types';
import { addTranslations } from '../../../app/i18n';

addTranslations({
    'xrd.spectrum.lines': ['Линии излучения', 'Emission lines'],
    'xrd.spectrum.wavelength': ['Длина волны {n}, Å', 'Wavelength {n}, Å'],
    'xrd.spectrum.intensity': ['Относительная интенсивность {n}', 'Relative intensity {n}'],
    'xrd.spectrum.remove': ['Удалить линию {n}', 'Remove line {n}'],
    'xrd.spectrum.add': ['Добавить линию', 'Add line'],
    'xrd.spectrum.hint': [
        'Спектр приближенно задан дискретными линиями. Отдельная ширина (FWHM) каждой линии не моделируется.',
        'Discrete lines approximate the spectrum. Individual line widths (FWHM) are not modeled.',
    ],
    'xrd.spectrum.count': ['Задайте от 1 до 5 линий.', 'Enter 1 to 5 lines.'],
    'xrd.spectrum.invalidWavelength': ['Укажите длину волны от 0,1 до 5 Å.', 'Enter a wavelength from 0.1 to 5 Å.'],
    'xrd.spectrum.duplicate': ['Эта длина волны уже указана.', 'This wavelength is already listed.'],
    'xrd.spectrum.underflow': ['Интенсивность слишком мала по сравнению с самой сильной линией.', 'Intensity is too small relative to the strongest line.'],
    'xrd.spectrum.invalidIntensity': ['Укажите конечную интенсивность больше нуля.', 'Enter a finite intensity above zero.'],
});

type SpectrumProps = {
    lines: readonly Line[];
    onChange: (lines: Line[]) => void;
    disabled?: boolean;
    t: T;
};

const maxLines = 5;

export function SpectrumControls({ lines, onChange, disabled, t }: SpectrumProps) {
    // Keep NumberField drafts attached to the same rows when an earlier line is removed.
    const [keys, setKeys] = useState(() => Array.from({ length: maxLines }, (_, i) => i));
    const strongest = lines.reduce((max, line) => Math.max(max, line.relative_intensity), 0);
    const update = (index: number, patch: Partial<Line>) => {
        onChange(lines.map((line, i) => i === index ? { ...line, ...patch } : line));
    };
    const remove = (index: number) => {
        if (index < keys.length) setKeys([...keys.filter((_, i) => i !== index), keys[index]]);
        onChange(lines.filter((_, i) => i !== index));
    };
    // 0 marks an unassigned wavelength: never invent a physical line on the user's behalf.
    const add = () => onChange([...lines, { wavelength_a: 0, relative_intensity: 1 }]);

    return <fieldset disabled={disabled}>
        <legend>{t('xrd.spectrum.lines')}</legend>
        <p className="analysis-note">{t('xrd.spectrum.hint')}</p>
        {(lines.length < 1 || lines.length > maxLines) && <p className="analysis-error" role="alert">{t('xrd.spectrum.count')}</p>}
        {lines.map(({ wavelength_a, relative_intensity }, i) => {
            const label = (name: string) => t(`xrd.spectrum.${name}`).replace('{n}', String(i + 1));
            const invalid = !Number.isFinite(wavelength_a) || wavelength_a < 0.1 || wavelength_a > 5;
            const duplicate = lines.findIndex(line => line.wavelength_a === wavelength_a) < i;
            return <div key={keys[i] ?? i} className="control-section">
                <NumberField label={label('wavelength')} value={wavelength_a} min={0.1} max={5}
                    onChange={value => update(i, { wavelength_a: value })}/>
                {(invalid || duplicate) && <small className="field-error" role="alert">
                    {t(invalid ? 'xrd.spectrum.invalidWavelength' : 'xrd.spectrum.duplicate')}
                </small>}
                <NumberField label={label('intensity')} value={relative_intensity} min={Number.MIN_VALUE}
                    onChange={value => update(i, { relative_intensity: value })}/>
                {(!Number.isFinite(relative_intensity) || relative_intensity <= 0) &&
                    <small className="field-error" role="alert">{t('xrd.spectrum.invalidIntensity')}</small>}
                {Number.isFinite(strongest) && relative_intensity > 0 && relative_intensity / strongest === 0 &&
                    <small className="field-error" role="alert">{t('xrd.spectrum.underflow')}</small>}
                <button type="button" disabled={lines.length <= 1} onClick={() => remove(i)}>{label('remove')}</button>
            </div>;
        })}
        <button type="button" disabled={lines.length >= maxLines} onClick={add}>{t('xrd.spectrum.add')}</button>
    </fieldset>;
}
