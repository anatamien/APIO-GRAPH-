import { Select } from '../../../../app/controls';
import type { rmrsCellOption } from './cell';
import type { XrdCif } from '../types';
import './cellTranslations';

type Props = {
    option: NonNullable<ReturnType<typeof rmrsCellOption>>;
    disabled: boolean;
    onChange: (phase: XrdCif) => void;
    t: (key: string) => string;
};

export function RmrslnCellControls({ option, disabled, onChange, t }: Props) {
    return <div className="rmrsln-cell">
        <Select layout="stack" label={t('rmrs.cell.source') + ': ' + option.original.name} value={option.selected}
            items={ [['original', t('rmrs.cell.original')], ['refined', t('rmrs.cell.refined')]] }
            disabled={disabled} onChange={value => onChange(value === 'refined' ? option.refined : option.original)}/>
        {option.selected === 'refined' && <p className="analysis-note">
            {t('rmrs.cell.applied')} {option.archived.map(v => Number(v).toPrecision(7).replace(/(?:\.0+|(\.\d*?)0+)$/, '$1')).join(' / ')}
        </p>}
    </div>;
}
