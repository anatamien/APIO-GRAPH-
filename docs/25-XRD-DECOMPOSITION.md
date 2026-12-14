# Разложение профиля Pawley и Le Bail / Whole-pattern decomposition

Это локальный этап P1.7. Он не меняет структурное уточнение или прежний WPD и не входит автоматически в опубликованный установщик.

В **Математика → Полнопрофильный анализ → Метод анализа** выберите **Pawley** или **Le Bail**. Выберите измерение, подтвердите назначение осей, задайте излучение и диапазон, загрузите CIF с корректной ячейкой и явной поддерживаемой симметрией. Координаты атомов не задают интенсивности. Фон оценивается отдельно и фиксируется при разложении; ручные узлы необходимо проверить и выбрать независимо от подгоняемого профиля. Участки, исключенные из подгонки, остаются в исходном измерении.

Оба метода используют симметричный Voigt с общими ширинами G и L. При необходимости можно уточнять параметры ячейки, нулевой сдвиг и ширины в заданных пределах, либо ввести Gaussian-приборную функцию явно. Начальные ширины не являются калибровкой. Split-Voigt, FCJ, связанная калибровка и структурный рецепт в этом режиме не применяются.

Pawley находит неотрицательные интегральные интенсивности взвешенным методом наименьших квадратов; Le Bail распределяет интенсивность между отражениями итеративно. В отчете проверьте остаток, причину остановки, ранг и неоднозначность перекрытий. Точно совпадающие отражения одной фазы могут объединяться; совпадающие группы разных фаз сохраняют отдельные идентификаторы. Низкий Rwp сам по себе не доказывает правильность модели или интенсивностей.

У отражений, чьи центры вне измеренного диапазона, в подгонку попадают лишь хвосты профилей; их интегральные интенсивности не следует трактовать как надежно определенные.

Режимы не определяют массовые доли фаз, размеры кристаллитов и микродеформации. Численные проверки на синтетических профилях не заменяют валидацию на приборном эталоне. Проекты с новыми результатами используют формат APH 1.12; исходные точки не меняются.

## Fixed discrete radiation lines

Pawley and Le Bail can use one to five explicitly entered wavelengths and positive relative intensities. Order is retained. The kernel normalizes the relative intensities and renormalizes over Bragg-accessible components for each reflection; out-of-window centers can still contribute tails. Each line uses the shared Voigt profile with the specified specimen widths and optional instrument function. Large profiles can exceed the existing 256-group or matrix budget. Narrow the fit interval explicitly; the solver does not silently prune reflections. Line-specific FWHM, full Rigaku WPD, structural refinement with the explicit spectrum, and instrument-equivalence claims are not part of this model. Disabling the list or switching to the structural method clears it and requires new radiation confirmation rather than silently treating it as one line.

The explicit list saves as APH 1.13, while previous mono/doublet projects keep their existing representation. See [Rigaku import](19-RIGAKU-IMPORT.md) for the corresponding reviewed draft workflow.

## English

In **Mathematics → Full-profile diffraction → Analysis method**, select **Pawley** or **Le Bail** and provide a scan, radiation, fit range and a CIF with a valid cell and explicit supported symmetry. Pawley uses weighted nonnegative least squares; Le Bail iteratively partitions intensity. Background is fixed during decomposition. Only symmetric Voigt is supported, optionally with an explicitly entered Gaussian instrument function and bounded refinement of cell, zero shift or common widths. Review termination, residuals, rank and overlap diagnostics before interpretation. These methods do not establish quantitative phase fractions, crystallite sizes, microstrain or instrument validation. Results are saved in APH 1.12 without changing source points.

### Numerical convergence

Pawley first uses scaled cyclic coordinate minimization. If it reaches the sweep budget, a bounded active-set pass may certify the same weighted nonnegative least-squares objective. APIO accepts the candidate only if it passes the original KKT threshold on the original weighted columns and does not worsen the weighted objective, to floating-point tolerance. Otherwise it reports the iteration limit. Convergence of the profile objective does not make overlapping integrated intensities unique. Le Bail still tests its separate intensity-sharing convergence and can report an iteration limit even when the profile changes very little.

When Le Bail exhausts its sweep budget before convergence, the report also shows the last maximum scaled change in a reflection area and the relative weighted change in the summed signal profile. The profile diagnostic excludes masked observations and does not change termination status or certify separate reflection intensities.

The dense solver checks its budget after the complete symmetry grouping and before preparing the background or building any profile or Gram matrix. A refusal reports the selected grid size N, all groups G, and the requested and allowed counts for G, N*G and N*G^2. N includes masked rows because the current implementation still allocates those rows. This forecast is an operation-count proxy for one evaluation, not a runtime estimate. Reflection-enumeration safety caps are separate; no reported count is extrapolated from a truncated group list.
