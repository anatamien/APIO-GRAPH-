# Changelog

## 1.5.4 - 2026-12-22

### Русский

- При сохранении отдельных копий одноименные графики получают разные имена. После закрытия всех вкладок новый проект не наследует путь старого APH.
- Ручной диапазон оси начинается с видимых границ. Undo переноса подписи сохраняет масштаб, а при смене области построения свойства открываются для нужной кривой.
- Ctrl+S сохраняет введенное в числовую ячейку значение или объясняет ошибку. Проблемные файлы пакетного импорта легче найти по строке и столбцу.
- Интеграл и производная показывают единицы выбранного набора. В редакторе осей появилась подсказка, как вывести единицы на график и в экспорт.
- Проверены повторное открытие APH, восстановление вкладок и экспорт SVG в заданном размере. Методы расчета и формат APH не менялись.

### English

- Separate copies of same-named graphs get distinct filenames. Closing all tabs clears the old workspace's save path.
- Manual axis limits start from the current view. Undoing an annotation move keeps the zoom, and switching plot areas retargets the open series editor.
- Ctrl+S commits a valid active measurement cell or explains why it cannot save. Batch import reports the row and column when it can identify a data error.
- Integral and derivative previews use the selected dataset's units. The axis editor explains how to display units on the plot and in exported figures.
- APH reopening, tab recovery, and physical-size SVG export were verified. Numerical methods and the APH format are unchanged.

## 1.5.3 - 2026-12-22

### English

- Drop multiple TXT, CSV, TSV or XY files at once, then overlay the curves or open each file in its own tab. Bad files are reported with a source line when available, without losing the good ones.
- Tell same-named curves apart. Changing axis appearance no longer resets the zoom, and saving an individual graph from a workspace preserves its original file association.
- Export SVG at the requested physical size in millimeters. Image filenames follow the graph title, and JPEG correctly indicates that it has no transparent background.
- See where pasted values will land, including uncertainty columns. Keyboard focus stays in the right place when switching tabs, editing the table, or working with graph objects and results.

Numerical methods and the APH format are unchanged.

### Русский

- Перетащите сразу несколько TXT, CSV, TSV или XY: кривые можно наложить на один график или открыть каждую в отдельной вкладке. Если один файл не читается, отчет покажет его имя и, когда известно, номер строки. Остальные данные сохранятся.
- Одноименные кривые теперь различимы. Настройка осей не сбрасывает зум, а отдельное сохранение графика из проекта не меняет его привязку к исходному файлу.
- SVG сохраняется в заданном размере в миллиметрах. Картинки получают имя графика, а режим JPEG предупреждает об отсутствии прозрачного фона.
- Предпросмотр вставки показывает, в какие столбцы попадут значения, в том числе погрешности. Клавиатурный фокус сохраняется при переключении вкладок, правке таблицы, работе с объектами и результатами.

Методы расчета и формат APH не изменились.

## 1.5.2 - 2026-12-22

### English

- Find the import action from the welcome screen. CSV import keeps valid numeric series alongside text columns, explains skipped rows, and remembers the X column when adding another curve.
- Keep the plot visible beside its settings and export panels. Export warnings clear when corrected, presentation axis labels stay on the page, and changing a line color keeps a custom marker outline.
- Tell same-named graphs apart without renaming them. Keyboard focus returns to the right controls after editing cells, renaming graphs, cancelling export, and opening graph objects or analysis previews.
- Find diffraction analysis and common operations by name. Add CIF files without scrolling down, get an explanation for inverted angle limits, and confirm before closing an unfinished diffraction setup.

Numerical methods and the APH format are unchanged.

### Русский

- Импорт доступен с экрана запуска. Текстовые столбцы CSV больше не мешают загрузке числовых рядов; причины пропуска строк видны, а при добавлении кривой сохраняется выбранный столбец X.
- График остается виден рядом с настройками и экспортом. Исправленная ошибка размера исчезает, подписи осей в режиме «Для презентации» помещаются на странице, а смена цвета линии сохраняет отдельно заданную обводку маркеров.
- Вкладки с одинаковыми именами теперь различимы без переименования графиков. После правки ячеек, переименования и отмены экспорта можно продолжать работу с клавиатуры.
- РФА и другие методы проще найти через поиск. Кнопка добавления CIF видна сразу, неверный диапазон углов объясняется, а закрытие незавершенной настройки требует подтверждения.

Методы расчета и формат APH не менялись.


## 1.5.1 - 2026-12-14

### English

- Pawley and Le Bail reports show Rwp, fit status and reflection-group count first. Fit details, phases, tables and technical explanations are available on demand.
- CIF inspection uses a shorter introduction and more readable notes. The original CIF is not modified.
- Graph properties now distinguish line mode from line style. Use **Make solid** to reset a patterned stroke without changing marker settings.

Numerical methods and the APH format are unchanged.

### Русский

- В отчетах Pawley и Le Bail сначала видны Rwp, статус подгонки и число групп отражений. Параметры, фазы, таблицы и пояснения можно раскрыть.
- В просмотре CIF короче вводный текст и крупнее пояснения. Исходный CIF не меняется.
- В свойствах графика «Тип линии» отделен от режима отображения. Кнопка «Сделать сплошной» убирает штрих или точки на линии, не меняя настройки маркеров.

Методы расчета и формат APH не менялись.

## 1.5.0 - 2026-12-14

### English

- Import supported Rigaku `.rmrsln` projects and compare archived peak curves with APIO's reconstruction. If the header disagrees with the stored angles or spacing, APIO uses the stored measurements and reports the mismatch.
- Fit larger powder scans with fixed-geometry Pawley and Le Bail modes. Le Bail reports profile convergence separately from ambiguity in overlapping reflection intensities.
- Estimate crystallite size with Scherrer. Without an instrument profile, the estimate is marked as uncorrected. Separating size from microstrain requires compatible instrument calibration.
- Save an experimental two-phase structural report in an APH project or export each phase to a new CIF. Existing files are never replaced. Reopening the APH does not run the fit; edited observations mark the saved report as stale.
- The pilot adjusts one uniform cell multiplier per phase and one symmetry-allowed atomic coordinate. It is not full Rietveld refinement, phase quantification, or an exact reproduction of Rigaku fitting. See the [full-profile guide](docs/15-FULL-PROFILE-ANALYSIS.md).

### Русский

- Импорт поддерживаемых проектов Rigaku `.rmrsln` и сравнение архивной кривой пиков с ее реконструкцией. При расхождении с заголовком APIO сохраняет фактические точки и показывает предупреждение.
- Отдельные режимы Pawley и Le Bail для больших дифрактограмм с фиксированной геометрией. В Le Bail сходимость профиля показана отдельно от неоднозначности интенсивностей перекрывающихся отражений.
- Оценка размера кристаллитов по Шерреру без приборного профиля помечается как оценка без поправки на приборное уширение. Для разделения размера и микродеформации нужна совместимая калибровка.
- Отчет экспериментального двухфазного уточнения можно сохранить в APH, а каждую фазу выгрузить в новый CIF. Существующие файлы не перезаписываются. При открытии APH расчет сам не запускается; если исходные точки изменились, отчет помечается как устаревший.
- В двухфазном режиме уточняются один общий масштаб ребер каждой ячейки и одна разрешенная симметрией атомная координата. Это не полный метод Ритвельда, не количественный фазовый анализ и не воспроизведение расчета Rigaku. Подробнее в [описании полнопрофильного анализа](docs/15-FULL-PROFILE-ANALYSIS.md).

## 1.4.1 — 2026-12-03

- Apply the shared compact interface to all scientific operations, graph/axis/object editors, source tables, data/results, Origin, import/export, settings, menus and dialogs. Panels resize with pointer or keyboard; primary actions stay visible while the body scrolls.
- Preserve compact/standard/large UI preferences locally, independent of APH documents and scientific drawing/export styles. Keep light and True Black themes consistent.
- Improve mixed table formatting, measured previews and explicit undoable Fit contents; preserve legacy manual table geometry and exact numeric strings. Give measurement tables a separate adjustable width.
- Block calculation/apply/export for invalid edited numeric drafts, without coercing untouched legacy values. Fix repeated input clearing and preserve Cancel access.
- Discard peak-fit previews when their source changes, revoke XRD previews when confirmation is removed, and isolate dialog keyboard/clipboard commands from the underlying graph. Native selects no longer move selected objects.
- Keep Original Origin resources and the current decoder scope; improve column mapping and cancellation without claiming universal OPJU compatibility.
- Include an updated Windows x64 offline installer. Numerical algorithms and APH schema versions are unchanged in this patch. See [interface changes and verification](docs/16-COMPACT-UI.md).

## 1.4.0 — 2026-12-02

- Add histograms, columns, horizontal bars, area, stem and step plots with per-series appearance, dependency-aware recalculation, undo/redo and full-data export.
- Add an experimental Rust full-profile diffraction module: TXT/RASX scans, user CIF phases, constrained refinement, optional WPD, cancellable native processing and portable APH results. Scientific assumptions and limitations are documented in [the module guide](docs/15-FULL-PROFILE-ANALYSIS.md).
- Extend APH document formats to retain the new representations and diffraction results while keeping earlier project formats readable.
- Address interface audit findings in large data tables, tab accessibility, table controls, Origin navigation and direct symbol insertion.
- Identify the unsupported CPYUA 4.3668 OPJU profile explicitly and preserve original Origin bytes; this does not add a complete OPJU decoder.
- The Windows x64 offline installer includes the new Rust module, dependency license notices and Microsoft's offline WebView2 runtime. No additional scientific runtime is required.

## 1.3.5 — 2026-10-27

- Keep an explicitly opened object inspector available while selecting cells or resizing the same table. Changing or clearing the object selection resets that permission, so selecting it again does not reopen properties without a double-click.
- Includes marquee/group movement, mixed-object alignment and equal gaps, safe cell Delete, infinite blank-sheet navigation and legacy APH compatibility from the versions below.

## 1.3.4 — 2026-10-27

- Selecting an object always clears its previous explicit inspector state. After deselecting an inspected object, one click selects it without reopening properties; double-click remains the explicit properties action.
- Includes the complete object-selection, table and blank-sheet improvements below.

## 1.3.3 — 2026-10-27

- Resize infinite-sheet tables at negative coordinates without jumping to the old page edge. Legacy page-anchored table corners convert to sheet coordinates when resized beyond that boundary.
- Includes the complete object-selection and table workflow improvements below.

## 1.3.2 — 2026-10-27

- Select multiple drawing objects with a marquee and move unlocked members together in one Undo step. Drawing properties open on double-click, leaving a single click available for selection, moving and copying.
- Snap text, tables and other drawings to neighbouring edges/centers; show equal-spacing guides and distances. Alt bypasses snapping.
- Delete/Backspace clears selected table cell contents without deleting the table or changing cell formatting/IDs.
- Blank sheets have an unbounded pan/zoom camera, out-of-page object placement, F9, APH persistence and finite-view export. Older sheets retain their previous page-object placement.
- Hide tools while the open-tabs menu is displayed, match Send to tab section typography, and remove the table keyboard-help paragraph.

## 1.3.1 — 2026-10-27

- Scientific presets grow table cells when their inherited font increases, preserving text, cell settings, IDs and anchors.
- Includes the complete 1.3 feature package below.

## 1.3.0 — 2026-10-27

- Bounded Gaussian, Lorentzian and normalized pseudo-Voigt peak fitting, including overlap, fixed parameters, bounds, optional baselines, full-data Worker computation and independent component/residual curves. Numerical comparisons cover SciPy TRF and NIST Gauss1.
- Symmetric absolute ΔX/ΔY: column import, manual edits, per-series constants, error-bar appearance, complete vector export and APIOPTS2 binary workspace storage. Older APH projects remain readable.
- Four scientific appearance presets, custom portable `.apiostyle` files, immutable previews, series appearance copy/paste and distinct monochrome export glyph/dash combinations.
- In-cell rich table editing, shared visible cell/range selection, merges, decimal formatting, full-range clipboard, independent row/column deletion, outer-edge resize, content fitting and alignment guides. Table properties open by double-click and temporarily hide if they cover the edited cell.
- Blank sheets, document-tab caption rename, object/table copying between tabs, explicit Send a copy actions and axis labels from the previous graph tab. Physical RU/EN text-tool shortcuts and direct axis-symbol insertion.
- Full point-mode exports batch large marker sets without discarding original observations. Scientific appearance and blank-sheet state survive export without affecting data or navigation.


## 1.2.1 — 2026-10-27

- Fit Origin worksheet and matrix row-number columns to the complete row index, including large tables and larger interface text. Numeric source values and graph geometry are unchanged.

## 1.2.0 — 2026-10-27

Data, analysis and portable workspaces. Includes the earlier 1.1 data/results milestone.

- Multi-tab APH workspaces retain exact point IDs and IEEE-754 values, current APIO edits and original/passive Origin resources. Cancellable worker validation covers inactive tabs before replacement; saves retain concurrent edits and Undo/Redo.
- Diagram tables with rich text, merges, source-value snapshots, thin default lines, direct grid creation and independent row/column drag. Vector and raster export share the same layout.
- Scientific symbol palette, safe last-applied tool parameters and searchable 1–100-tab navigation.
- Experimental isolated Origin structural viewer and supported 2D XY page transfer. Compact column widths scan full immutable numeric buffers in bounded worker blocks; actual curve references supply column-meaning hints.
- Fixed transferred-page label editing/Cancel hit testing, Origin startup recovery cleanup, header tab controls and unnecessary table repaint during pan.
- Separate APH document icon; Windows x64 offline installer with bundled WebView2. Origin support is partial, not a complete implementation of roadmap 1.4.

### Signal processing

- Manual, selected-background polynomial and true banded AsLS baseline correction, with independent baseline/corrected result curves and chart-editable nodes.
- Maxima/minima detection with prominence, physical/sample distance, interpolated half-prominence widths, incomplete-edge diagnostics and a virtual result table with full-precision CSV/TSV export.
- Signed region integration with movable X boundaries, zero/reference baseline, union-grid interpolation, independent fill/label settings and dependency recalculation.
- Cancellable numerical Worker packets, generation/input guards, shared paired-baseline solves and cached immutable peak tables; no numerical calculation during navigation or appearance edits.
- `.aph` schema 1.1.0 with strict structured scientific results and metadata-only migration of existing 1.0 projects. Original schema remains supported.
- Confirmed scientific overlays in SVG/PNG/JPEG and strict B/W export; native CSV/TSV save dialog. See [numerical methods and limitations](docs/10-SIGNAL-ANALYSIS.md).

### Data and results (1.1 milestone, included in 1.2.0)

- A temporary, searchable and virtualized dependency tree for source datasets, processing operations, derived curves and scalar results.
- Direct access to curve properties, tables, independent visibility, renaming and calculation sources; annotations remain a separate section.
- Editing existing processing parameters with preview/cancel and one Undo command. Recalculation retains IDs, individual styles and the viewport.
- Indexed dependency invalidation, topological branch recalculation, cascade deletion with linked-object confirmation and stale-response protection.
- Transferable numeric Worker packets and per-job numerical result reuse; no full-document copy for recalculation. Curve geometry is cached independently; dense collections reuse batched SVG markers.
- Existing `.aph` schema 1.0.0 remains unchanged. Result labels and source units use its existing extensible calculation parameters. Old projects retain their data and styling.

## 1.0.0 — 2026-10-22

First accepted Windows release.

- TXT/CSV/TSV import, table paste and manual entry; independent tabs with explicit append.
- Editable axes, series, markers and legend; text, subscript/superscript, lines, arrows, callouts and regions.
- Numerical analysis, derived-result styling, recalculation and independent visibility.
- Stable dense-point display and batched SVG screen markers; original measurements and export precision retained.
- Virtual data table, direct series properties and safe partial-entry drafts.
- Complete `.aph` projects, per-graph undo/redo and local recovery.
- SVG/PNG/JPEG export with DPI, dimensions and original/greyscale/black-and-white colours.
- English/Russian; light, True Black and system themes; wheel zoom, F9 and pinnable tools with visible active state.
- Windows x64 offline NSIS installer including WebView2, `.aph` association and AG icons.
- GPL-3.0-only source release with third-party notices.

The initial Windows installer is unsigned. A currently verified signed/notarized macOS release is not included. Performance measurements do not establish 244 FPS presentation on every display or GPU.
