import { addTranslations } from '../../../../app/i18n';

addTranslations({
    'rmrs.replay.title': ['Архивные пики WPD', 'Archived WPD peaks'],
    'rmrs.replay.scope': [
        'Экспериментальная проверка без новой подгонки. Сравниваются только пики без фона, а не измеренный сигнал.',
        'Experimental check with no refitting. Both curves show peaks only, without background or measured counts.',
    ],
    'rmrs.replay.metric': ['Взвешенное относительное расхождение', 'Weighted relative discrepancy'],
    'rmrs.replay.grid': ['Точек исходной сетки', 'Original grid points'],
    'rmrs.replay.weight': ['Вес 1/σ² по архивной σ', 'Weight 1/σ² using archived σ'],
    'rmrs.replay.chart': ['Пики из архива и их воспроизведение', 'Archived and replayed peaks'],
    'rmrs.replay.archived': ['Архив', 'Archive'],
    'rmrs.replay.projected': ['Воспроизведение', 'Replay'],
    'rmrs.replay.intensity': ['Интенсивность', 'Intensity'],
    'rmrs.replay.maximum': ['Макс. |Δ|', 'Max |Δ|'],
    'rmrs.replay.sampled': [
        'На графике сохранены минимумы и максимумы по участкам. Расхождение рассчитано по всем точкам.',
        'The plot retains local minima and maxima. The discrepancy uses every point.',
    ],
    'rmrs.replay.signed': [
        'Знаки сохранены для проверки архива. Это не физическая модель профиля.',
        'Signs are retained to check the archive. This is not a physical profile model.',
    ],
    'rmrs.replay.eta': ['Строк с η вне [0, 1]', 'Rows with η outside [0, 1]'],
    'rmrs.replay.terms': ['Отрицательных вкладов линий', 'Negative line contributions'],
    'rmrs.replay.negatives': ['Точек с отрицательной суммой', 'Negative replay points'],
    'rmrs.replay.invalid': [
        'Пики и исходная сетка не согласуются. Повторите проверку ветви.',
        'The peak data and grid are inconsistent. Check the archive branch again.',
    ],
});
