# Development

Run commands in the directory containing `package.json` and `src-tauri`.

## Requirements

- Node.js 24 and pnpm 11.25.0, matching `package.json` and the CI workflows.
- Rust and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). CI uses Rust 1.99.1.
- On Windows, Microsoft C++ build tools and CMake 3.20 or newer. The native Origin helper is built from the bundled sources. Set `CMAKE` if CMake is not discoverable.

Development and installer builds need internet access to obtain dependencies. The offline installer includes the runtime needed by end users.

## Start the application

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

For a browser preview, run `pnpm dev` and open the local address it prints. Browser previews do not provide native raw Origin decoding or the Rust full-profile diffraction calculation. They can inspect supported saved results. Do not treat browser checks as native WebView2 verification.

## Checks

```sh
pnpm typecheck
pnpm lint
pnpm test
pnpm test:e2e
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml --locked
pnpm check:repository
```

Windows browser checks use installed Microsoft Edge. To use another supported test browser, set `PLAYWRIGHT_CHANNEL` and install that browser first. Optional external scientific fixtures are kept outside the repository. A skipped fixture check does not establish support for its data.

For a change to numerical processing, verify the scientific result and the source measurements as well as the interface. Check the affected import, preview, apply, recalculation, Undo/Redo, APH save/reopen and export path. Screen detail reduction must not change numerical input, stored measurements or final exports. See [contributing](../CONTRIBUTING.md) for repository and review expectations.

## Build the Windows installer

Build on Windows x64.

```sh
pnpm exec tauri build --ci --bundles nsis -- --locked
```

The output is written to `src-tauri/target/release/bundle/nsis/`. The build downloads NSIS and the Microsoft runtime when required. End users receive Microsoft's offline WebView2 installer with the application and do not need Node.js, Rust or development tools.

The source includes a macOS target. A tested macOS or Linux distribution is not provided. Windows acceptance does not establish compatibility, signing or notarization on another platform.

Installer behaviour and the current unsigned-release limitation are described in [installation and FAQ](21-INSTALLATION-AND-FAQ.md). Historical release verification is recorded in the [interface document](16-COMPACT-UI.md) and [changelog](../CHANGELOG.md).

## Repository structure

| Directory | Contents |
| --- | --- |
| `src/` | Interface, data model, numerical operations and rendering |
| `src-tauri/` | Native file handling, scientific worker, window and installer configuration |
| `schemas/` | APH schemas |
| `examples/` | Self-contained APH example projects |
| `tests/` | Unit, integration and browser workflow checks |
| `docs/` | User documentation, methods and dependency notices |
