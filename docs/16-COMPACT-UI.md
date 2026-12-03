# Compact scientific interface — 1.4.1

The compact system applies to all 16 scientific operations, data/results, source measurements, Origin, import/export, graph/axis/object editors, tables, settings, menus and confirmations.

## Panels and controls

Resize a panel using its edge or the named keyboard separator. Parameters adapt to the available width; scrolling the body leaves the primary action available. Less frequent settings and scientific explanations use disclosures or context help. Full long names remain available through their control or tooltip.

Settings offers compact, standard and large interface controls. Width and density are local application preferences: they do not change document fonts, graph geometry, export styles or the APH format. The existing light and True Black themes remain available.

![Compact scientific interface, light theme](images/compact-interface-light.png)

![Compact scientific interface, True Black](images/compact-interface-dark.png)

## Scientific editing and tables

- Calculation and application remain separate steps. Changing the peak-fit source or revoking diffraction input confirmation invalidates the corresponding preview.
- Invalid edited numeric drafts block calculation/application/export and identify the field to correct. Cancel remains available. Opening an older project does not coerce its untouched values to current UI limits.
- Mixed cell ranges show mixed formatting. Choosing an alignment or style applies it to the selected range even when it equals the first cell's value.
- **Fit contents** uses the existing undoable layout command. Old tables retain manual dimensions until explicitly fitted or edited; source strings such as `34,80 ± 3,05` are preserved.
- The measurement table has an independently adjustable width and virtual rows; complete source numbers remain available.
- Confirmation dialogs retain focus and prevent Delete, Escape and clipboard commands from reaching the graph underneath. Arrow keys inside native selectors affect that selector.
- Origin mapping and cancellation share the same visual system. Decoder support and scientific limitations remain those in the [Origin guide](11-ORIGIN-COMPATIBILITY.md).

## Verification

The interface implementation was verified before release packaging with 400 automated module tests, 16 Rust XRD core tests and 323 browser workflow checks, with no failures. Two optional checks were not run: the external Origin corpus and the extended numerical/export stress scenario. Thirteen separate performance checks were enabled and passed, including large workspaces, source tables and Origin conversion cancellation.

Real screenshots cover all 16 operations at wide/narrow sizes, RU/EN, both themes and representative density modes; object editors, tables, dialogs, invalid input, cancellation and empty states have additional coverage. Numerical algorithms and APH schemas are unchanged in this patch; compatibility, exact source retention, Undo/Redo and SVG/PNG/JPEG export are exercised by the existing suite.

Sequential before/after measurements used identical 100,000- and 1,000,000-point files with 50 objects, Edge headless, 1440 × 900, DPR 1 and three runs per size/version. Median opening times were 215.0 → 222.1 ms and 1191.4 → 1204.7 ms. Navigation rAF p95 was approximately 8.1 ms in both versions. These development-browser measurements show no observed navigation regression; they are not native WebView or physical input-to-display latency measurements, and three runs do not establish statistical significance.

The installer is built for Windows 10/11 x64 and contains Microsoft's offline WebView2 installer. It is unsigned. Clean-Windows installation, real OS scaling and manual screen-reader testing are not established by the automated checks. Native screenshot/input automation could not activate the test window; browser and Rust evidence are reported separately.

The experimental diffraction and partial Origin capabilities retain their [scientific](15-FULL-PROFILE-ANALYSIS.md) and [format](11-ORIGIN-COMPATIBILITY.md) limitations.
