# Импорт ветвей RMRSln

В текущих локальных исходниках проекты Rigaku открываются через **Математика → Полнопрофильный анализ → Открыть проект RMRSln**. Выберите ветвь, нажмите **Просмотреть ветвь**, изучите отчёт и добавьте измерение с архивными кривыми. Доступно в настольном приложении. Сохранённый результат импорта доступен для просмотра в браузерной сборке.

## Содержимое

Поддержан исследованный профиль ZIP/XML с RootNode 1.0.1.0 и NodeContent Powder XRD 2.0.0.0. Ветви связаны с деревом по числовым путям в порядке preorder. Другая версия требует отдельной проверки. В каждом импорте сохраняются имя архива, SHA256 и путь ветви.

Из `MeasuredProfile/RawProf/Profile` переносятся исходные X, Y и третий столбец σ при его наличии. Сетка заголовка может противоречить массиву. Используются фактические сохранённые координаты. Немонотонные координаты, отрицательные значения и признаки обработки сохраняются с замечанием. Требования полнопрофильного расчёта проверяются отдельно при явном запуске.

В исследованном корпусе третий столбец соответствует оценке Rigaku DEFAULT с учётом нормировки. σ сохраняется без повторного масштабирования. Заголовок `counts` переносится дословно и требует проверки физического смысла единиц пользователем. Для нового расчёта пользователь подтверждает назначение данных и задаёт излучение. Автоматически принимается только явная монохроматическая запись Ka1. Многокомпонентный спектр требует явного ввода длины волны и отношения интенсивностей.

Сохранённые WPPF/Profile, WPPF/Background и фазовые WPFProfile импортируются как независимые архивные кривые на собственных сетках. Они изначально скрыты и обозначены как импортированные результаты. В части исследованных проектов сохранённые кривые противоречивы. Их сумма и смысл полного рассчитанного профиля автоматически не восстанавливаются.

Параметры WPPF, PDSample и PDInstrumentModel доступны в таблице с поиском и страницами. Строки, атрибуты ограничений, параметры отражений и атомные свойства служат архивной записью. Макросы, ограничения, нестандартные установки пространственных групп, фазовые доли и методы размера/деформаций требуют самостоятельных проверенных реализаций для использования в ядре APIO. Отчёт перечисляет остальные неподдержанные разделы. Настройка нового расчёта выполняется через существующую модель APIO и пользовательский CIF.

## Черновик расчета APIO / Editable APIO draft

After importing a branch, select its measured trace and use **Use as APIO draft**. This creates a fresh editable panel state, not a saved or running calculation. It suggests the actual measured 2-theta range, not a reconstructed Rigaku fit range, and proposes weighting by the retained sigma only if all values are usable for that purpose. The stored sigma is not necessarily an independently measured uncertainty. The confirmation of axis and intensity still belongs to the user. An archived vendor curve cannot be used as the observed scan.

Only explicitly supported radiation is prefilled. For the verified CuKa_5 archive profile the draft copies all five ordered wavelengths and relative intensities into Pawley. Review them before calculating or switch to Le Bail; no line is silently discarded. Ambiguous archives still require manual radiation entry. This discrete model does not apply the archived per-line FWHM; source CIFs and APIO profile/background settings must be provided separately. The original points, uncertainties, provenance and archived fit remain unchanged. A new calculation is an APIO result, not a replay of the Rigaku result. Comparing the fits requires equivalent radiation, structural model, background, range and weights.

## Хранение и отзывчивость

Добавление ветви — одна операция Undo/Redo. Измерение, σ, кривые и отчёт сохраняются вместе в APH через существующие наборы данных и расширения `rmrslnImports` и `importedSnapshots`. Внешний файл для просмотра сохранённого импорта не требуется. Научные схемы прежних расчётов остаются доступными новой программе. Импортированные параметры не создают исполняемый расчётный рецепт.

Архив передаётся существующим механизмом блоков по 256 КиБ и отдельным ограниченным двоичным кадром в изолированный Rust-процесс. JSON-лимит прежних расчётов составляет 32 МиБ. RMRSln имеет отдельный предел 64 МиБ для архива и 128 МиБ для суммарного распакованного содержимого. Файл XML ограничен 16 МиБ, дерево — 2048 узлами и 64 ветвями, измерение — 200 000 точек, кривые — 64 и 1 000 000 точек суммарно, запись параметров — 131 072 поля и 16 МиБ текста с путями. Общий ответ процесса ограничен 96 МиБ. Ограничения проверяются до применения данных.

Отмена завершает принадлежащий запросу процесс. Запоздалый результат закрытого/изменённого просмотра не применяется. Навигация использует неизменяемые массивы и кэш поиска импортов. Таблица архивных параметров показывает 40 строк на странице.

## Проверки

Синтетические проверки охватывают точные значения, выбор ветви, отрицательные сценарии формата, двоичный транспорт, сохранение, Undo/Redo, отмену и повторное открытие APH. Частный корпус пользователя остаётся локальным. Подтверждённое чтение конкретного корпуса описывает проверенный профиль формата. Поддержка всех редакций RMRSln и полная эквивалентность Rigaku потребуют следующих этапов.

### Original CIF or archived refined cell

For Pawley and Le Bail, add the source CIF to an imported measurement. The **Unit cell for the fit** selector is shown only when one saved phase is matched by its imported CIF file name, data block, and exact space-group setting, with a complete physically valid cell. Choose **Original CIF cell** (default) or **Refined Rigaku cell** for that phase. APIO changes only the six cell parameters and any derived volume in its calculation copy, preserving the existing atom positions, symmetry operations, and original disk file. The applied recipe keeps the choice when reopened and can return to the original cell. Spaces in the group symbol are ignored; different axis settings, unrecognized CIF layouts, or incomplete or ambiguous archives are not converted. This option does not import refined atom sites, vendor peak profiles, or phase fractions, and does not reproduce the vendor calculation.
