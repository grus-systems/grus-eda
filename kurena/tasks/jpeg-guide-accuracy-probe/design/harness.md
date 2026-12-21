# jpeg-guide-accuracy-probe — Harness

Two committed files, same split as every sibling probe:

- `tests/designs/jpeg/guide_accuracy_probe.sh` — phase driver,
  container re-exec, Tcl generation, openroad process captures.
- `tests/designs/jpeg/emit_guide_accuracy_probe.py` — stdlib-only
  emitter/parser. All parsing pure; no subprocess timeouts
  anywhere (runtime is measured, never bounded — sibling rule).

Run root: `DP = tests/designs/jpeg/runs/guide-accuracy-probe/`
(gitignored). Everything the probe produces lives under it,
including picorv32 staged inputs — the probe is jpeg-namespaced
per the spec `## Files`.

## Run layout

```
runs/guide-accuracy-probe/
  artifacts/artifacts.json            verdict + every pinned input
                                      + upstream manifest records
  derived/jpeg.cts.sdc                jpeg.sdc + set_propagated_clock
  upstream/jpeg/ours/{jpeg.cts.legalized.def, jpeg.ours.guide,
                      jpeg.drt.ours.def}
  upstream/jpeg/ref/{jpeg.cts.legalized.def, jpeg.ref.guide,
                     jpeg.drt.ref.def}
  upstream/picorv32/legalized.def     shared guide-stage DEF
  upstream/picorv32/refval/{picorv32.refval.guide,
                           picorv32.drt.refval.def}
  upstream/picorv32/guide_iso/{picorv32.guiso.guide,
                               picorv32.drt.guiso.def}
  spef/jpeg.ours.guide.spef           grus sta --spef-out (host)
  spef/picorv32.guide_iso.guide.spef  grus sta --spef-out (host)
  surfaces/manifest.json               8-leg surface manifest
                                      (emit surfaces-meta, host)
  surfaces/<design>/<chain>/<stage>/  one dir per openroad process:
    surface.tcl                        generated Tcl (tokens stamped)
    openroad_surface.{command,exit,runtime_s,log}
    analysis_scalars.tcl               set k v scalars ("w" mode)
    endpoints.tsv                      per-endpoint dump
    <stage>.parasitics.spef            mode-dependent SPEF provenance
    skipped.txt                        only when the leg's inputs
                                       were absent upstream
  surfaces/openroad.version.txt       `openroad -version` capture
                                      (environment block source)
  guide-spef/guide_spef.json           grus sta run records
  compare/comparison.json              full parsed comparison
```

`<design> ∈ {jpeg, picorv32}`,
`<chain> ∈ {ours, ref}` for jpeg / `{refval, guide_iso}` for
picorv32, `<stage> ∈ {guide, routed}` → exactly 8 surface dirs.

## Shell phases

`guide_accuracy_probe.sh` accepts
`all|artifacts|guide-spef|surfaces|compare|comparison|census`
(`comparison` is a `compare` alias, sibling convention).

- `artifacts` (host) → `emit artifacts`: pins committed inputs,
  resolves upstream roots, copies + verifies the manifest,
  regenerates + hash-checks `derived/jpeg.cts.sdc`. Writes
  `artifacts/artifacts.json`; nonzero exit on `missing`/
  `mismatch`.
- `guide-spef` (host) → `emit guide-spef`: guarded on
  `artifacts.json` verdict `ok` (else `skipped.txt` + refuse).
  `cargo build --release -p grus-eda` once, then two
  `grus-eda sta` runs (argv/exit/runtime/spef-sha recorded per
  run under `guide_spef.<design>.<chain>` in a phase record
  `guide-spef/guide_spef.json`).
- `surfaces` (container) → the only phase needing `openroad`.
  The host wrapper first runs `emit surfaces-meta >
  surfaces/manifest.json` (host python3 — the 8-leg manifest is
  the single source of truth for DEF/SDC/guide/SPEF/RCX/
  out-dir paths; the shell may hardcode the same rows instead,
  the emitter manifest is preferred), then re-execs itself
  inside `ghcr.io/librelane/librelane:3.0.16` with the same
  docker/colima fallback, `-v REPO_ROOT:/work`,
  `-v PDK_HOST_ROOT:/pdk`, `-e PDK_ROOT=/pdk`,
  `-w /work/tests/designs/jpeg` — copied verbatim from
  `flow_probe.sh`'s re-exec block. The container body iterates
  `surfaces/manifest.json`, generates each `surface.tcl` via
  `write_tcl`, and runs `run_openroad` per leg into the
  per-surface dirs. A surface whose upstream inputs are absent
  gets `skipped.txt` and is not run; other surfaces still run.
  Writes `surfaces/openroad.version.txt`.
- `compare`/`comparison` (host) → `emit compare`: parses every
  capture into `compare/comparison.json`. Missing legs become
  `null` + reason, never exceptions.
- `census` (host) → `emit census`: projects `comparison.json`
  into committed `guide_accuracy_probe_census.json`.

`all` = artifacts → guide-spef → surfaces → compare → census.
Each phase re-validates the `artifacts.json` verdict before
running (the flow probe's `skip_unless_artifacts_ok`
discipline): verdict ≠ `ok` → `skipped.txt` in the phase dir,
nonzero exit, no stale comparison.

## Capture invalidation

Before each phase body runs (host or container), the phase's own
invalidation function removes that phase's products plus
downstream comparison outputs — same pattern as
`invalidate_chain_*`/`invalidate_analyze` in `flow_probe.sh`:

- `artifacts` → removes `artifacts/artifacts.json`,
  `derived/`, `upstream/`, `compare/comparison.json`.
  (The committed `guide_accuracy_probe_census.json` is never
  removed by invalidators — only `census` rewrites it, from a
  fresh comparison.)
- `guide-spef` → removes `spef/`, `guide-spef/`, `surfaces/`,
  `compare/comparison.json` — the two `guide_ours_spef`
  surfaces consume `spef/`, so a re-run invalidates the whole
  surfaces tree rather than half of it.
- `surfaces` → removes `surfaces/`, `compare/comparison.json`.
  `container_reexec.*` removed by the host wrapper only (the
  in-container invalidator must not unlink the log the host
  `docker run` is writing through the bind mount — flow-probe
  lesson, kept verbatim).
- `compare`/`census` → no invalidation (pure projection).

A failed re-exec writes failure-shaped captures
(`openroad_surface.log` = re-exec failure text, `.exit` = rc)
so the census classifies this attempt, never stale outputs.

## Emitter helpers (reuse by import, gf180mcu modules on sys.path)

Same import surface as `emit_flow_probe.py` — pure,
path-independent functions only; anything bound to a sibling's
directory constants is reimplemented locally:

- `emit_reader_probe`: `iso_now`, `sha256_file`, `read_json`,
  `read_text`, `logical_path`, `tool_version`
- `emit_placement_probe`: `inum`, `fnum`, `probe_warnings`,
  `first_error_with_stream`, `parse_check_placement`,
  `container_path`, `logical_argv`
- `emit_cts_probe`: `parse_scalars` (the `set k v` scalar
  reader), `parse_census_file` if needed
- `emit_cts_quality_probe`: `RE_ANALYZE_BEFORE`,
  `RE_ANALYZE_TIME`, `_check_block` — our markers are named
  `SURFACE-BEFORE`/`SURFACE-TIME`; either reuse the regexes
  with renamed patterns compiled locally or reuse the compiled
  pair after renaming — implementer's choice, recorded in code.

**Not imported** (jpeg-local sibling, bound to its own run
dir): `emit_flow_probe._derive_cts_sdc` — its recipe is
re-implemented locally (~10 lines) because the function writes
to the flow probe's `DP`, not ours. Percentile/stat helpers for
endpoint distributions are likewise re-implemented locally
(~15 lines, documented formula — the cts-probe precedent:
linear-interpolation percentiles, population stdev, no numpy).

New local code: upstream manifest tables + root resolution +
copy/verify, `guide_spef` host runner (subprocess, no timeout),
surface log/Tcl/scalars/TSV parsers, endpoint pairing +
distribution math, cross-prediction matrix, census projection.

## Pins / determinism / invalidation / no-timeout

- Every committed input sha256-pinned (upstream.md tables);
  upstream artifacts sha256-verified against committed censuses
  — the "sha256 verification of every committed input" acceptance
  is mechanically checkable from `artifacts.json` +
  `inputs.files[]`-style records in the census.
- Determinism: no randomness, no wall-clock in outputs except
  `generated_at`/runtimes; surface Tcls are pure functions of
  the staged inputs; `tcl_identical_modulo_paths` diffs the
  generated Tcls **within each parasitic mode** after blanking
  `/work/` lines — `guide_ours_spef` (2 legs), `guide_ref`
  (2 legs), `routed` (4 legs) → three bools (the flow-probe
  `tcl_identical_modulo_def_path` precedent, adapted: the modes
  differ by construction, so cross-mode identity is not
  asserted; within-mode identity proves only the input paths
  differ).
- No subprocess timeouts: `grus-eda sta` on jpeg is unmeasured
  at this DEF size; a timeout would convert a slow-but-valid
  measurement into a false failure. Runtime recorded, never
  bounded.
- Container re-exec env identical to `flow_probe.sh`
  (`PROBE_DOCKER_ROUTE`, `PROBE_HOST_UNAME`,
  `PROBE_REPO_ROOT_HOST`, `PROBE_MACHINE` recorded in
  `environment`).
