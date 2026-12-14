# Полнопрофильный анализ / Full-profile diffraction

Экспериментальный модуль APIO GRAPH 1.4.0. Входит в установщик Windows x64; дополнительные научные среды устанавливать не требуется.

В исходниках добавлен следующий инкремент P0: [управляемое уточнение параметров](17-XRD-REFINEMENT.md). Он вводит отдельный явно выбираемый метод и APH 1.6, сохраняя прежний расчёт для старых рецептов. Разделы ниже описывают исходный ограниченный режим; статус опубликованного установщика проверяется отдельно.

В локальных исходниках добавлен [импорт ветвей RMRSln](19-RIGAKU-IMPORT.md) с точными измерениями, архивными кривыми и отчётом переноса.

В локальных исходниках доступны отдельные режимы [Pawley и Le Bail](25-XRD-DECOMPOSITION.md). Они не заменяют структурное уточнение или WPD.

## Работа в приложении

Откройте **Математика → Полнопрофильный анализ**. Выберите исходный набор, подтвердите назначение X = 2θ в градусах и Y = несглаженная интенсивность. Данные не сортируются и не обрезаются до положительных значений автоматически.

1. Добавьте от 1 до 6 пользовательских CIF, каждый не более 1 МиБ.
2. Укажите длину волны, при необходимости вторую линию и отношение интенсивностей. Для TXT/RASX с заголовками параметры считываются при импорте. Без сведений об излучении длину волны нужно указать явно.
3. Задайте диапазон и фон. Автоматические опоры требуют просмотра; ручные — 4–64 строки «2θ, уровень, допуск» с возрастающим углом. Допуск положительный. Можно менять шаг узлов и гибкость сплайна.
4. В дополнительных параметрах доступны предел изменения рёбер ячейки, сдвиг 2θ, слоистое уширение/текстура [001] и калиброванная гауссова приборная функция Caglioti U/V/W в градусах². Угловые параметры ячейки используют границы ядра ±7° в рамках симметрии.
5. При необходимости включите WPD. Нажмите **Рассчитать**, проверьте профиль и параметры, затем **Добавить результат**. До применения документ не меняется.

In English: **Mathematics → Full-profile diffraction**. The Rust calculation is
available in the desktop app. The browser build can inspect/export saved results;
it does not substitute a different optimizer.

## Измерения и статистические веса

TXT/RASX можно открыть из окна анализа. Для многопрофильного файла пользователь выбирает банк. Импорт сохраняет отсчёты и параметры излучения. Статистические веса RASX учитывают коэффициент ослабления; в документе они представлены через σY, а погрешности на графике изначально скрыты. Возврат к весам из σY отличается от исходного веса не более обычного округления Float64.

Доступны `1 / max(I, 1)` и веса из положительных σY. Для второго варианта учитываются постоянные либо индивидуальные неопределённости исходного набора. Они являются выбранной моделью весов, а не новой независимой оценкой шума.

Первый этап поддерживает до 200 000 точек, до 16 банков в импортируемом файле, файл измерений до 16 МиБ. Общий запрос ограничен 32 МиБ; JSON-представление байтов может достичь этого предела раньше размера файла. Неконечные значения, отрицательные интенсивности, повторные/убывающие X, недостаточный диапазон и некорректные CIF дают явную ошибку.

## Модель и результаты

По CIF вычисляются отражения и структурные интенсивности. Совместно уточняются масштабы фаз, допускаемые симметрией параметры ячеек, уширение и общий сдвиг. Атомные координаты, заселённости и изотропные параметры смещений берутся из CIF без уточнения.

WPD использует фиксированный фон выбранной структурной модели, отдельное условное стартовое уточнение и свободные неотрицательные площади отражений/совпадающих групп с асимметричным псевдо-Фойгтом. Его Rwp и таблица отражений показаны отдельно. Модельные проценты берутся из структурного расчёта.

Применение добавляет общий профиль, фон, остаток, вклады фаз, а при WPD — его профиль и остаток. Это отдельные расчётные серии с независимым оформлением. Остатки и вклады фаз изначально скрыты; их можно включить в **Данные и результаты**. Там же находятся параметры, σ, замечания и постраничная таблица отражений.

Параметры, диапазон и исходные данные можно изменить и пересчитать существующим механизмом. Отмена, ошибка и устаревший ответ не применяют частичные результаты. В смешанной цепочке Rust- и обычные вычисления идут по зависимостям и применяются атомарно. Ошибка помечает зависимые результаты недействительными, сохраняя прежние значения для просмотра. Изменения вида, цвета и навигация пересчёт не запускают.

## Сохранение и воспроизводимость

Проекты с полнопрофильным расчётом используют схему `1.5.0`. В `.aph` входят измерения, исходный текст CIF, параметры, версия алгоритма, расчётные серии, таблицы и замечания. Внешние пути к файлам для восстановления расчёта не требуются. Новая версия продолжает читать схемы 1.0–1.4; старому приложению для новых возможностей требуется обновление.

Поддерживаются Undo/Redo, существующий SVG/PNG/JPEG-экспорт и независимая видимость серий. Тяжёлый расчёт выполняет отдельный Rust-процесс. Результат передаётся бинарным ответом, JSON разбирается в Worker, численные массивы передаются через Float64Array.

## Научные ограничения

Фазовые доли нормированы по включённым кристаллическим фазам и зависят от выбранных моделей. Малый Rwp требует оценки остатка и устойчивости. σ — условная внутренняя оценка; при плохой обусловленности или достижении границы выводится отсутствие оценки. Без приборной калибровки D — кажущийся размер по наблюдаемому уширению; микродеформации не отделяются. При заданной приборной функции используется предположение о нулевой микродеформации.

Это ограниченный структурный полнопрофильный режим, а не реализация всех возможностей Rietveld-пакетов. Полный стандарт CIF, автоматический поиск всех неизвестных фаз, пакетный выбор моделей и импорт сохранённых RMRSln-уточнений в этом этапе не добавлены. Правила из исследовательского отчёта для S01–S35 не зашиты в общий алгоритм.

## Контрольные результаты

При независимом запуске Rust-ядра на материалах пользователя восстановлены S03 и S35: Rwp структурного расчёта совпал с архивным; расхождение WPD — менее 2 × 10⁻¹¹ процентного пункта. Сетки и исходные значения сохранились точно. Проверено чтение 35 RASX через собранный настольный исполняемый файл с точным сохранением отсчётов и исходных весов. Материалы пользователя остаются локальными и не входят в репозиторий.

Перенос проверен на этих случаях и встроенных синтетических тестах. Это не устанавливает точность для любых образцов, пространственных групп, приборов или CIF.

- [Rietveld refinement guidelines, IUCr](https://journals.iucr.org/j/issues/1999/01/00/gl0561/).
- [Hill & Howard, 1987](https://doi.org/10.1107/S0021889887086199).

## Two-phase structural refinement pilot

This desktop preview is a separate, experimental control, not the
ordinary **Refine profile** operation. It fits two nonnegative phase scales,
one uniform cell-edge multiplier per phase and one symmetry-allowed atomic
coordinate. Cell angles, edge ratios, wavelength, Voigt widths, reflection
support, background and observation weights are held fixed. No phase fractions
or uncertainty estimates are reported.

Load the original two CIF files in order, select the exact observation series,
confirm the 2θ assignment and use a single radiation line. Open a reviewed
JSON request in **Two-phase structural refinement (experimental)**. The request
contains `version: 1`, two ordered `phases` (CIF text and verified source
and symmetry-operation hashes, dilation bounds, signed HKL and LP entries),
`geometry`, `coordinate`, and the equally sized arrays `x_deg`, `intensity`,
`sigma`, `fixed_background` and `held_out`. The latter marks independent
check points, not input to the optimizer. The selected data, wavelength and
CIF text must match the request. APIO does not invent an LP list, a fixed
background or a measurement uncertainty. The synthetic fixture in
`tests/e2e/xrd-joint-structure-pilot.spec.ts` demonstrates the recipe fields.

A supported result is local to the specified model and bounds. If the fit is
ambiguous, weakly separated, at a bound, or fails to stop reliably, the pilot
does not display fitted values. The observed and predicted curves are only a
preview. For a supported fit, Save report to project stores the last reviewed
recipe and result in an undoable APH extension. Reopening does not recompute or
change the graph or source CIF. A changed or removed source is flagged as stale.

For a supported fit, **Save CIF copy for phase** re-runs the reviewed recipe
before offering a native Save As dialog, including when started from a current
saved report. It exports one phase at a time, retaining its symmetry and
changing only the uniform cell edges and, for the selected refined site, its
coordinates. Only the explicit numeric scalar CIF subset is supported; files
outside that subset are refused. The destination must be new: the original
and any pre-existing file are never replaced. Reopening an APH alone does
not recompute or export anything.
