import { addTranslations } from '../../../../app/i18n';

addTranslations({
    'rmrs.recipe.title': ['Черновик APIO из Rigaku', 'APIO draft from Rigaku'],
    'rmrs.recipe.ready': ['Параметры нового черновика:', 'New draft settings:'],
    'rmrs.recipe.review': ['Часть параметров нужно проверить вручную.', 'Some settings need manual review.'],
    'rmrs.recipe.blocked': ['Из этой ветви нельзя создать черновик.', 'This branch cannot be used for a draft.'],
    'rmrs.recipe.range': ['Диапазон, °', 'Measured range, °'],
    'rmrs.recipe.fitRange': ['Диапазон подгонки, °', 'Fit range, °'],
    'rmrs.recipe.wavelength': ['Длина волны, Å', 'Wavelength, Å'],
    'rmrs.recipe.weights': ['Веса', 'Weights'],
    'rmrs.recipe.counting': ['1 / max(I, 1) (допущение APIO)', '1 / max(I, 1) (APIO assumption)'],
    'rmrs.recipe.uncertainty': ['1 / σ² по сохраненной σ (оценка, не независимое измерение)', '1 / σ² from stored σ (an estimate, not an independent measurement)'],
    'rmrs.recipe.limits': [
        'Настройки WPPF и доли фаз остаются в архиве. Перед расчетом добавьте CIF и проверьте модель.',
        'WPPF settings and phase fractions stay in the archive. Add CIF files and check the model before calculating.',
    ],
    'rmrs.recipe.reset': [
        'Новый черновик заменит несохраненные настройки. Измерение и сохраненные расчеты не изменятся.',
        'A new draft replaces unsaved settings. The measurement and saved calculations stay unchanged.',
    ],
    'rmrs.recipe.apply': ['Использовать как черновик APIO', 'Use as APIO draft'],
    'rmrs.recipe.active': [
        'Черновик открыт. Проверьте параметры и подтвердите исходное измерение. Расчет не запускался.',
        'Draft opened. Check the settings and confirm the source measurement. No calculation has run.',
    ],
    'rmrs.recipe.issue.source': [
        'Исходное измерение не найдено или не совпадает с записью импорта. Заново импортируйте ветвь.',
        'The source measurement is missing or does not match the import record. Import the branch again.',
    ],
    'rmrs.recipe.issue.processed': [
        'Профиль уже обработан. Выберите исходное измерение.',
        'The profile is marked as processed. Select a raw measurement.',
    ],
    'rmrs.recipe.issue.axis': ['Нужна ось 2θ в градусах.', 'The axis must be 2θ in degrees.'],
    'rmrs.recipe.issue.confirmAxis': [
        'Указаны градусы, но тип оси не подтвержден. Проверьте, что это 2θ.',
        'The axis is in degrees. Verify that it represents 2θ.',
    ],
    'rmrs.recipe.issue.grid': [
        'Нужно от 40 до 200 000 точек со строго возрастающими углами в пределах 0–170°.',
        'Use 40 to 200,000 points with strictly increasing angles within 0–170°.',
    ],
    'rmrs.recipe.issue.intensity': [
        'Интенсивности должны быть конечными и неотрицательными, хотя бы одна больше нуля.',
        'Intensities must be finite and nonnegative, with at least one positive value.',
    ],
    'rmrs.recipe.issue.units': [
        'Для расчета нужны интенсивности в отсчетах. Проверьте единицы измерения.',
        'Fitting requires intensities in counts. Check the measurement units.',
    ],
    'rmrs.recipe.issue.wavelength': [
        'Не удалось однозначно определить длину волны. Укажите ее вручную.',
        'The wavelength is missing or ambiguous. Enter it manually.',
    ],
    'rmrs.recipe.issue.spectrum': [
        'APIO не может точно воспроизвести этот спектр. Компоненты не отбрасываются автоматически. Длина волны не подставляется. Выберите излучение вручную.',
        'APIO cannot reproduce this spectrum exactly. No components are discarded automatically. Wavelength is not filled in automatically. Choose the radiation manually.',
    ],
    'rmrs.recipe.issue.sigma': [
        'Для весов 1 / σ² нет подходящих значений σ. Проверьте допущение APIO о весах.',
        'No usable σ values for 1 / σ² weighting. Check the APIO weighting assumption.',
    ],
    RMRS_ARCHIVE_NOT_MEASUREMENT: [
        'Это архивная кривая Rigaku. Для расчета выберите исходное измерение.',
        'This is an archived Rigaku curve. Select the original measurement for fitting.',
    ],
});
