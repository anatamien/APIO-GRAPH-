import { addTranslations } from '../../../../app/i18n';

addTranslations({
    'rmrs.cell.source': ['Ячейка для расчета', 'Unit cell for the fit'],
    'rmrs.cell.original': ['Исходная из CIF', 'Original CIF cell'],
    'rmrs.cell.refined': ['Уточненная из Rigaku', 'Refined Rigaku cell'],
    'rmrs.cell.applied': ['Только для расчета APIO; файл CIF не меняется. a / b / c (Å), α / β / γ (°):', 'Used only by the APIO fit; the CIF file is unchanged. a / b / c (Å), α / β / γ (°):'],
    'rmrs.cell.hint': ['Выбор уточненной ячейки появится после добавления CIF с совпадающими именем, блоком и установкой группы симметрии.', 'The refined cell option appears for a CIF with a matching file name, data block and space-group setting.'],
    'RMRS_CELL_SOURCE': ['Связь уточненной ячейки с архивом не подтверждена. Добавьте исходный CIF заново.', 'The refined cell could not be verified against this archive. Add the original CIF again.'],
});
