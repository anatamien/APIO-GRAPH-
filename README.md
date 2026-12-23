# APIO GRAPH

APIO GRAPH turns experimental data into scientific plots and exports publication figures as SVG. Free, open source, and runs offline.

[<img src="docs/images/download-windows.png" alt="Download for Windows" width="245" height="38">](https://github.com/anatamien/APIO-GRAPH-/releases/download/v1.5.4/APIO-GRAPH-1.5.4-windows-x64-offline-setup.exe)

[Portable ZIP](https://github.com/anatamien/APIO-GRAPH-/releases/download/v1.5.4/APIO-GRAPH-1.5.4-windows-x64-portable.zip) · [User guide](docs/USER_GUIDE.md) · [Русский](README.ru.md)

![Twenty synthetic diffraction scans on a single plot in APIO GRAPH](docs/images/batch-import-example.png)

**[Download the example: TXT + APH + SVG](examples/batch-import-example.zip).** Drop the 20 TXT files into the app and choose a single graph. The archive includes the saved APH project and exported SVG. The data are synthetic.

## Features

| Area | Tools |
| --- | --- |
| Plotting | X–Y curves, histograms, columns, horizontal bars, area, stem and step plots with individual series styles. [Plot types](docs/14-PLOT-TYPES.md) |
| Signal processing | Baseline correction, smoothing, peak detection, differentiation, integration, interpolation and statistics. [Methods and limits](docs/10-SIGNAL-ANALYSIS.md) |
| Curve fitting | Linear, polynomial, exponential and power regression, plus bounded Gaussian, Lorentzian and pseudo-Voigt peak fitting with components and residuals. [Peak fitting](docs/13-PEAK-FITTING-AND-STYLES.md) |
| Scientific editing | Axes, legends, symbols, subscripts and superscripts, measurement uncertainties, annotations, editable tables, blank sheets and appearance presets. [Editing guide](docs/USER_GUIDE.md#оформление-графика) |
| Data management | TXT/CSV/TSV import, table editing, separate sources and results, dependency recalculation, Undo/Redo and portable multi-tab `.aph` projects. [Data and results](docs/USER_GUIDE.md#данные-и-результаты) |
| Export | Vector SVG and raster PNG/JPEG with size, DPI and colour settings, including strict black-and-white output. [Export guide](docs/USER_GUIDE.md#экспорт) |

<details>
<summary>True Black theme</summary>

![APIO GRAPH in the True Black theme](docs/images/editor-dark.png)

</details>

## Example projects

Open an `.aph` file in the application to inspect its data, calculations and formatting. The [example gallery](docs/22-EXAMPLES.md) shows the projects before you download them.

- [Basic graph](examples/example.aph) — a linear dataset, axes and a linked callout.
- [Signal processing](examples/signal-processing.aph) — a synthetic signal, baseline correction, peak detection and integration.
- [Annotations and calculation](examples/annotated-calculated.aph) — a linear trend with editable annotations.
- [Data and results](examples/data-and-results.aph) — source datasets, smoothing, a derivative and a fitted trend.
- [Peak fitting](examples/peak-fitting.aph) — synthetic overlapping peaks with fitted components and residuals.

## Installation and documentation

Get the Windows 10/11 x64 installer or portable ZIP from the [latest release](https://github.com/anatamien/APIO-GRAPH-/releases/latest). See [installation and FAQ](docs/21-INSTALLATION-AND-FAQ.md) for runtime, checksum and unsigned-installer details.

Read the [user guide](docs/USER_GUIDE.md) for the editing workflow and [development guide](docs/20-DEVELOPMENT.md) for source builds and checks. Changes are recorded in the [changelog](CHANGELOG.md). [Report an issue](https://github.com/anatamien/APIO-GRAPH-/issues/new/choose) or read [contributing](CONTRIBUTING.md) to help with the project.

## Experimental

- [Powder X-ray diffraction analysis](docs/15-FULL-PROFILE-ANALYSIS.md) supports TXT/RASX scans, user CIF phases, constrained full-profile refinement and optional WPD. Results depend on the supplied models and documented assumptions. Automatic phase identification is not provided.
- [Origin viewing and transfer](docs/11-ORIGIN-COMPATIBILITY.md) supports selected document profiles and objects. Reconstruction and transfer are partial. Full OPJU decoding and visual or analytical equivalence are not established.

## Citation and license

For research use, see [CITATION.cff](CITATION.cff) and identify the software version and scientific method used.

Copyright © 2026 anatamien. Source code is licensed under [GPL-3.0-only](LICENSE). Dependencies retain their own [notices](docs/THIRD_PARTY_NOTICES.md) and [license texts](docs/licenses/README.md).
