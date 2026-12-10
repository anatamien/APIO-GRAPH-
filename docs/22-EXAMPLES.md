# Example projects / Примеры проектов

[English README](../README.md) · [Русский README](../README.ru.md) · [User guide / Руководство](USER_GUIDE.md)

Download a project using GitHub’s **Download raw file** button, then open the `.aph` file in APIO GRAPH. Each project includes its data and saved settings. The examples use demonstration data. Screenshots below were captured directly in the published application’s interface, using its current plotting and analysis tools.

Скачайте проект кнопкой **Download raw file** на странице файла и откройте `.aph` в APIO GRAPH. Данные и настройки включены в проект. Примеры используют демонстрационные данные. Скриншоты сняты непосредственно в интерфейсе опубликованной версии приложения.

## XY plotting / Построение графика

[Open example.aph](../examples/example.aph)

Five observations with a linear relationship, axes, markers and drawing objects. To calculate a regression, open **Mathematics**, select **Linear fit**, inspect the preview and add the result.

Пять точек с линейной зависимостью, оси, маркеры и графические объекты. Для расчёта регрессии откройте **Математика → Линейная регрессия**, проверьте предпросмотр и добавьте результат.

![XY measurements in APIO GRAPH](images/example-plotting.png)

## Signal processing / Обработка сигнала

[Open signal-processing.aph](../examples/signal-processing.aph)

A synthetic triangular signal on a linear baseline, with saved baseline correction, peak detection and signed integration. Use **Data and results** to inspect the processing parameters and derived datasets. The long decimal shown for the integral is the value saved in the project.

Синтетический треугольный сигнал с линейным фоном, коррекцией базовой линии, поиском пика и интегрированием со знаком. В панели **Данные и результаты** доступны параметры обработки и расчётные наборы. Длинная десятичная запись интеграла соответствует сохранённому значению проекта.

![Baseline correction and a derived signal](images/example-signals.png)

## Annotations and calculations / Оформление и расчёты

[Open annotated-calculated.aph](../examples/annotated-calculated.aph)

A linear trend, a point-linked callout, a marker and editable text. Additional demonstration objects remain available in **Graph objects** and can be shown individually. The saved presentation uses the measurements and calculations from the original example.

Линейный тренд, выноска с привязкой к точке, маркер и редактируемый текст. Дополнительные демонстрационные объекты доступны в **Объекты графика**, где их можно включать отдельно. Оформление использует исходные измерения и расчёты примера.

![A scientific graph with a linked annotation](images/example-annotations.png)

## Data and results / Данные и результаты

[Open data-and-results.aph](../examples/data-and-results.aph)

Two source datasets, smoothing, differentiation, a linear fit, integration and statistics. Edit a source value to mark its dependent calculations outdated, then use **Recalculate outdated**. Visibility and styles belong to each curve.

Два исходных набора, сглаживание, производная, линейная регрессия, интеграл и статистика. Измените исходную точку и пересчитайте устаревшие зависимые результаты. Видимость и оформление задаются для каждой кривой.

![Source datasets, calculations and numerical statistics](images/example-data-results.png)

## Peak fitting / Аппроксимация пиков

[Open peak-fitting.aph](../examples/peak-fitting.aph)

A synthetic signal with two overlapping Gaussian peaks and a linear baseline. The project includes the calculated sum, both components, residual and baseline as separate datasets. Open the fit in **Data and results** to inspect its parameters or change them through **Edit processing parameters**. Show the residual using its visibility control in **Data and results**. The fit is unweighted and carries the application’s uncertainty note.

Синтетический сигнал с двумя перекрывающимися пиками Гаусса и линейной базовой линией. Суммарная кривая, обе компоненты, остаток и базовая линия сохранены отдельными наборами. Параметры доступны в **Данные и результаты → Изменить параметры обработки**. Остаток можно включить кнопкой видимости в **Данные и результаты**. Расчёт выполнен без весов, с соответствующим пояснением об оценке погрешностей.

![Gaussian components and residual in APIO GRAPH](images/example-peak-fitting.png)
