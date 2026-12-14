import {addTranslations} from '../../../app/i18n';
addTranslations({
 'jointPilot.title':['Структурное уточнение двух фаз (эксперимент)','Two-phase structural refinement (experimental)'],
 'jointPilot.scope':['Один масштаб ячейки на фазу и одна атомная координата. Фон, веса и параметры пиков заданы в проверенном рецепте.','One cell scale per phase and one atomic coordinate. The reviewed recipe fixes background, weights and peak shapes.'],
 'jointPilot.requirements':['Подтверди ось 2θ, выбери одну линию излучения и добавь два CIF.','Confirm the 2θ axis, select one radiation line and add two CIF files.'],
 'jointPilot.load':['Открыть рецепт (.json)','Open recipe (.json)'],
 'jointPilot.ready':['Рецепт совпадает с текущими фазами и точками:','Recipe matches the current phases and observations:'],
 'jointPilot.run':['Проверить подгонку','Run check'],
 'jointPilot.cancel':['Остановить','Stop'],
 'jointPilot.running':['Выполняется структурное уточнение…','Refining the structural model…'],
 'jointPilot.error.XRD_JOINT_RECIPE_SOURCE':['Рецепт не совпадает с выбранными точками, длиной волны или CIF.','The recipe does not match the selected observations, wavelength or CIF files.'],
 'jointPilot.error.XRD_JOINT_STRUCTURE_REQUEST':['Нужен проверенный рецепт двухфазной подгонки с фоном и контрольными точками.','A reviewed two-phase recipe with background and held points is required.'],
 'jointPilot.error.generic':['Не удалось выполнить проверку.','The check could not be completed.'],
 'jointPilot.status.supported-local':['Найдена локально устойчивая подгонка.','A locally supported fit was found.'],
 'jointPilot.status.not-separated':['Данные не разделяют вклады или параметры фаз.','The data do not separate the phases or their parameters.'],
 'jointPilot.status.alternative-minima':['Разные старты дали разные решения.','Different starts produced different solutions.'],
 'jointPilot.status.active-bound':['Параметр уперся в заданную границу.','A parameter reached its bound.'],
 'jointPilot.status.solver-stopped':['Устойчивое решение пока не подтверждено.','A stable solution was not confirmed.'],
 'jointPilot.edges':['изменение ребер ячейки','cell-edge change'],
 'jointPilot.coordinate':['Смещение в выбранном дробном направлении:','Offset along the selected fractional direction:'],
 'jointPilot.held':['Ошибка на отложенных точках:','Held-point error:'],
 'jointPilot.notSaved':['Только проверка. Проект и исходные CIF не изменены.','Check only. The project and source CIF files are unchanged.'],
});

addTranslations({
 'jointPilot.store':['Сохранить отчет в проекте','Save report to project'],
 'jointPilot.replace':['Заменить отчет в проекте','Replace report in project'],
 'jointPilot.savedTitle':['Сохраненный структурный отчет','Saved structural report'],
 'jointPilot.savedSource':['Набор данных:','Dataset:'],
 'jointPilot.savedScope':['Снимок расчета и его настроек. При открытии не пересчитывается.','Snapshot of the result and recipe. Not recalculated on opening.'],
 'jointPilot.savedStale':['Исходные точки изменились или удалены. Для нового отчета нужен повторный расчет.','The source observations changed or were removed. Run a new check to make a current report.'],
});

addTranslations({
 'jointPilot.export':['Копия CIF для фазы','Save CIF copy for phase'],
 'jointPilot.exporting':['Перепроверяется расчет для копии CIF…','Rechecking the fit for the CIF copy…'],
 'jointPilot.exported':['Новая копия CIF сохранена:','New CIF copy saved:'],
 'jointPilot.error.XRD_STRUCTURE_EXPORT_UNSUPPORTED':['Этот CIF содержит записи вне поддерживаемого формата копии. Исходник не изменен.','This CIF contains records outside the supported copy format. The original was not changed.'],
});
