# jpeg-guide-optimism-probe — Harness

Two committed files, same split as every sibling probe — but
**host-only**: no phase invokes `openroad`, `grus-eda`, `cargo`,
or docker. The shell script is a thin phase driver + verdict
guard; all real work is stdlib Python in the emitter.

- `tests/designs/jpeg/guide_optimism_probe.sh` — phase dispatch,
  artifacts-verdict guards, per-phase invalidation.
- `tests/designs/jpeg/emit_guide_optimism_probe.py` — stdlib-only
  extractors/joiner/census emitter. All parsing pure; no
  subprocess timeouts anywhere (runtime is measured, never
  bounded — sibling rule; the only subprocesses are
  `git worktree list` and `sha256sum`-equivalent in-process
  hashing).

Run root: `DP = tests/designs/jpeg/runs/guide-optimism-probe/`
(gitignored). Everything the probe produces lives under it,
including staged upstream copies.

## Run layout

```
runs/guide-optimism-probe/
  artifacts/artifacts.json            verdict + every pinned input
                                      + both upstream manifests
  upstream/flow/ours/{jpeg.ours.guide, jpeg.drt.ours.def,
                      jpeg.cts.legalized.def}
  upstream/flow/ref/{jpeg.ref.guide, jpeg.drt.ref.def,
                     jpeg.cts.legalized.def}
  upstream/accuracy/ours/{guide.spef, routed.spef}
  upstream/accuracy/ref/{guide.spef, routed.spef}
  extract/def/<chain>.json             per-net routed geometry
                                       + is_clock + gcellgrid
  extract/guide/<chain>.json           per-net implied WL/vias
                                       + parse_status
  extract/spef/<chain>.<stage>.json    per-net RC (4 files)
  extract/extract.json                 phase record: per-source
                                       parse_status + selfchecks
  compare/per_net.<chain>.jsonl        joined per-net records
  compare/comparison.json              full metric comparison
```

`<chain> ∈ {ours, ref}` throughout.

## Shell phases

`guide_optimism_probe.sh` accepts
`all|artifacts|extract|compare|comparison|census`
(`comparison` is a `compare` alias, sibling convention).

- `artifacts` (host) → `emit artifacts`: pins committed inputs,
  resolves both upstream roots, copies + verifies the 10-file
  manifest, stamps the TLEF. Writes `artifacts/artifacts.json`;
  nonzero exit on `missing`/`mismatch`.
- `extract` (host) → `emit extract`: guarded on
  `artifacts.json` verdict `ok` (else `skipped.txt` + refuse).
  Parses all 10 staged files into the `extract/` tree; writes
  `extract/extract.json` with per-source `parse_status`,
  `nets_parsed` vs header counts, the implied-WL selfcheck
  (ours guide total must equal the planning-verified
  1,400,555,100 DBU — a drift here means the rule or grid
  assumption broke, recorded as `selfcheck` evidence not a
  silent pass), clock-classification counts vs the flow-census
  expectations, and per-file runtimes.
- `compare`/`comparison` (host) → `emit compare`: joins the
  extract products into `compare/per_net.<chain>.jsonl` +
  `compare/comparison.json`. Missing/broken extract products
  become `null` + reason per chain, never exceptions; a verdict
  ≠ `ok` yields `first_blocking_class: artifact_acquisition`
  with the extract tree ignored (stale products are never
  consumed under a bad verdict).
- `census` (host) → `emit census`: projects `comparison.json`
  into committed `guide_optimism_probe_census.json`; refuses
  with `compare/skipped.txt` + nonzero exit when the comparison
  is absent, unparsable, or carries a different artifacts
  verdict than the current one.

`all` = artifacts → extract → compare → census. Only `extract`
re-validates the `artifacts.json` verdict before running (the
`skip_unless_artifacts_ok` discipline — it is the phase that
parses unverified bytes): verdict ≠ `ok` → `extract/skipped.txt`,
nonzero exit, and `compare/` is invalidated so no stale
comparison survives. `compare`/`census` are pure projections —
they always run and record the verdict as evidence.

## Capture invalidation

Same pattern as sibling `invalidate_*` functions — each phase
removes its own products plus downstream outputs before running:

- `artifacts` → removes `artifacts/artifacts.json`,
  `upstream/`, `extract/`, `compare/`.
  (The committed `guide_optimism_probe_census.json` is never
  removed by invalidators — only `census` rewrites it, from a
  fresh comparison.)
- `extract` → removes `extract/`, `compare/`.
- `compare`/`census` → no invalidation (pure projection).

## Emitter helpers (reuse by import, gf180mcu + jpeg modules on sys.path)

Same import surface as `emit_flow_probe.py` — pure,
path-independent functions only; anything bound to a sibling's
directory constants is reimplemented locally:

- `emit_reader_probe`: `iso_now`, `sha256_file`, `read_json`,
  `read_text`, `logical_path`
- `emit_congestion_probe` (gf180): `parse_guide_file`,
  `unescape_guide_name` — the guide-block parser and name
  unwrapper, used verbatim
- `emit_drt_probe` (gf180): `nets_entries` (count-verified NETS
  record splitter), `def_units`, `PATH_KEYWORDS`, `_def_fail`
- `emit_flow_probe` (jpeg, same `tests/designs/jpeg` dir so its
  path constants bind correctly; main-guarded, import
  side-effect free): `def_metrics_sky130` — the independent
  DEF totals cross-check (metrics.md §1) — and
  `_parse_guide_file` if the path rebind is wanted
  (`congestion.parse_guide_file` + `rel_design` rebind is
  equally fine)
- `emit_placement_probe`: `inum`, `fnum` if needed
- `emit_cts_probe`/`emit_flow_probe`: `parse_scalars`-family
  helpers are NOT needed (no Tcl captures exist in this probe)

New local code (~the bulk of the emitter): upstream manifest
tables + two-root resolution + copy/verify (adapted from
`emit_guide_accuracy_probe.py`'s `resolve_upstream`, generalized
to per-group roots), the per-net DEF record parser (decl-region
fanout/pin-instance extraction + statement-region token walk
tracking per-statement layer — metrics.md §1; record splitting
and totals cross-check reuse `drt`/`emit_flow_probe` helpers),
the guide box→segment→via model (metrics.md §2), the SPEF
parser (NAME_MAP, units, CAP/RES), the per-net joiner, bucket/
class assignment, distribution math (percentile/stats helpers
re-implemented locally per the cts-probe precedent — linear
interpolation, population stats, no numpy), and census
projection.

## Pins / determinism / invalidation / no-timeout

- Every committed input sha256-pinned where an oracle exists
  (the two census JSONs are presence+parse oracles; the TLEF is
  stamped `{path, bytes, sha256}`); all 10 upstream files
  sha256-verified against committed-census fields before
  staging — mechanically checkable from `artifacts.json`.
- Determinism: extraction is a pure function of staged bytes;
  JSON outputs sort keys where order isn't semantic; net
  records emit in file order (DEF/guide/SPEF order is itself
  deterministic).
- No subprocess timeouts: parsing ~330 MB of text is measured,
  never bounded; a slow-but-valid run is data, not a failure.
- No container env vars, no `PROBE_DOCKER_ROUTE`, no re-exec —
  `environment` records `{python, platform}` plus quoted
  `openroad_version`/`grus_eda_version` from the accuracy
  census for provenance context only.
