# APIO diffraction core

Rust full-profile calculations adapted from the user-supplied research engine
`xrd-fit 0.9.3-fixed-background-export`. The package contains numerical source
only; measured scans, user CIF files, archived Rigaku solutions and reports are
not distributed here.

APIO changes include in-memory requests/CIF input, bounded typed validation,
explicit radiation settings, byte-based TXT/RASX import, a fixed in-memory WPD
background, and a one-request process protocol. Phase selection is explicit;
sample-specific Ni/Co decisions and the research Python batch scripts are excluded.

The structural model retains the archive's atomic coordinates/occupancies.
It refines scales, symmetry-compatible cells, profile widths, optional layered
broadening/texture and zero shift. Optional WPD frees nonnegative reflection
areas against the retained structural background. Model fractions are not WPD
fractions. Apparent sizes require the documented instrument assumptions.

The optional version-1 `refinement` recipe selects `apio-xrd-2` / `bounded-lm-v1`.
It adds physical fixed/refined parameters, bounds and exact affine links. The
legacy multistart search initializes a bounded least-squares refinement that
re-solves linear nuisance parameters at each residual evaluation. Omitting the
recipe preserves `apio-xrd-1`. A `parameters` request inspects the supported CIF
parameters without fitting observations. See `../../docs/17-XRD-REFINEMENT.md`.
The old phase uncertainty estimates are suppressed in constrained mode; local
rank/correlation diagnostics are not a validated experimental uncertainty.

`apio-xrd` is linked into the desktop executable. APIO launches its own executable
with `--apio-xrd-worker`, using private pipes and no extra user installation.
The frontend never runs the scientific optimization. Stage messages begin with
`P`, a complete UTF-8 JSON result with `R`, and an error with `E`. Cancellation
kills and reaps only the owned child; no partially completed result is applied.

Run the numerical tests with:

```powershell
cargo test --manifest-path src-tauri/xrd-core/Cargo.toml --locked
```

The thin standalone binary accepts the same JSON request on stdin for independent
testing; it is not a second application dependency. Native lifecycle tests in
`src-tauri/src/xrd.rs` are opt-in and use `APIO_XRD_WORKER_EXE` pointing to the
built desktop executable.

The adapted Rust code and APIO integration are GPL-3.0-only. The derived
`src/it92.tsv` table retains its MPL-2.0 attribution and license; see
`../../docs/licenses/gemmi/`. Rust dependencies retain their individual licenses
listed in `../../docs/THIRD_PARTY_NOTICES.md`.
