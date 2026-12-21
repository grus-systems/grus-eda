# jpeg-guide-optimism-probe — Upstream artifact acquisition

Every measured input is a product of a prior probe run. The
`artifacts` phase resolves **two** source roots, sha256-verifies
every required file against the sha256 recorded in a *committed*
census before copying, stages verified bytes into this probe's
scratch, and refuses downstream phases on `missing`/`mismatch`.
It never re-runs an upstream stage and never regenerates a
reference artifact — same acquisition-by-copy discipline as
`jpeg-guide-accuracy-probe`'s upstream.md, extended to a second
source root.

## Source roots

Each artifact group comes from exactly one worktree root.
Resolution is per-group (the two roots may resolve differently):

Candidate roots, in order:

1. `$GUIDE_OPTIMISM_UPSTREAM_ROOT` — optional override; a
   directory containing `tests/designs/...` (tests and hosts
   where worktrees were cleaned).
2. Every `git worktree list --porcelain` entry (parsed
   host-side), including this worktree — this probe's own
   `runs/` is empty by construction, so self-resolution finds
   nothing and moves on.

For group `flow` the required prefix is
`tests/designs/jpeg/runs/flow-probe/`; for group `accuracy` it is
`tests/designs/jpeg/runs/guide-accuracy-probe/`. (jpeg-only
probe; picorv32 artifacts are never touched.)

A candidate root is scored per manifest file as
`present`/`sha256_match`/`sha256_mismatch`. A root is
**eligible** for a group only when every manifest file is present
AND every sha256 matches the census oracle — copies are verified
*before* staging. The first eligible root wins and is recorded
as `upstream.<group>.source_root` + `source_worktree`; rejected
roots' per-file verdicts are recorded as evidence.

Verdict contribution per group:

- some root eligible → copy its files, `ok`;
- no eligible root, but ≥1 root had all files present with ≥1
  hash mismatch → `mismatch`;
- otherwise → `missing`.

Observed at planning (not hardcoded): `flow` →
`.kurena/wt/jpeg-flow-probe`, `accuracy` →
`.kurena/wt/jpeg-guide-accuracy-probe`.

## `flow` manifest — source census: `tests/designs/jpeg/flow_probe_census.json`

Expected sha256 is read from the committed census at artifacts
time via a tiny `dig(census, "a.b.c")` path resolver — no
duplicated constants.

| staged copy (`runs/guide-optimism-probe/upstream/flow/…`) | upstream path under `…/runs/flow-probe/` | census JSON path → field |
|---|---|---|
| `ours/jpeg.ours.guide` | `chain-ours/route/jpeg.ours.guide` | `guides.ours.sha256` (`b71c2eea…`) |
| `ours/jpeg.drt.ours.def` | `route-ours/jpeg.drt.ours.def` | `routing.ours.outputs.routed_def.sha256` (`d0d7b0dd…`) |
| `ours/jpeg.cts.legalized.def` *(context)* | `chain-ours/dp/jpeg.cts.legalized.def` | `displacement.ours.legalized_def.sha256` (`76ed768b…`) |
| `ref/jpeg.ref.guide` | `chain-ref/jpeg.ref.guide` | `guides.ref.sha256` (`f4231420…`) |
| `ref/jpeg.drt.ref.def` | `chain-ref/jpeg.drt.ref.def` | `routing.ref.outputs.routed_def.sha256` (`eb797f20…`) |
| `ref/jpeg.cts.legalized.def` *(context)* | `chain-ref/jpeg.cts.legalized.def` | `displacement.ref.legalized_def.sha256` (`ad9abd5b…`) |

The two `*.cts.legalized.def` files are staged as **context**
role: not consumed by any metric, used only for (a) GCELLGRID
cross-check of the guide grid and (b) netlist-identity evidence
(guide/DEF/SPEF net sets should match the pre-route netlist).

Secondary oracle: `guide_accuracy_probe_census.json`
`inputs.upstream.jpeg.files[]` records the same six sha256s —
the emitter cross-checks them and records agreement as evidence
(a disagreement between the two committed censuses is itself a
finding → `mismatch`).

## `accuracy` manifest — source census: `tests/designs/jpeg/guide_accuracy_probe_census.json`

These are the exact parasitic files the accuracy probe's STA
surfaces consumed — the guide-stage SPEFs *are* the estimates
under test, and the routed SPEFs are the OpenRCX extraction the
routed STA used.

| staged copy (`…/upstream/accuracy/…`) | upstream path under `…/runs/guide-accuracy-probe/` | census JSON path → field |
|---|---|---|
| `ours/guide.spef` | `spef/jpeg.ours.guide.spef` | `designs.jpeg.chains.ours.surfaces.guide.spef_sha256` (`fa2566c4…`) |
| `ours/routed.spef` | `surfaces/jpeg/ours/routed/routed.parasitics.spef` | `designs.jpeg.chains.ours.surfaces.routed.spef_sha256` (`279870ad…`) |
| `ref/guide.spef` | `surfaces/jpeg/ref/guide/guide.parasitics.spef` | `designs.jpeg.chains.ref.surfaces.guide.spef_sha256` (`e3c692af…`) |
| `ref/routed.spef` | `surfaces/jpeg/ref/routed/routed.parasitics.spef` | `designs.jpeg.chains.ref.surfaces.routed.spef_sha256` (`4555cd18…`) |

All four sha256s were re-verified byte-for-byte against the live
files at planning. Provenance of each SPEF (which Tcl/command
produced it) is recorded in the accuracy census's surface
records and `guide_spef` block — quoted in `methods`, not
re-executed.

## Committed-input pinning (same `artifacts` phase)

| input | oracle |
|---|---|
| `tests/designs/jpeg/flow_probe_census.json` | presence + parses; it IS the `flow` oracle |
| `tests/designs/jpeg/guide_accuracy_probe_census.json` | presence + parses; it IS the `accuracy` oracle + `optimism_context` source |
| `tests/designs/picorv32/flow_ablation_probe_census.json` | **not** an input — jpeg-only probe, recorded in `not_run` |
| sky130 `sky130_fd_sc_hd__nom.tlef` (`~/.ciel/sky130A` → same `resolve_pdk` layout as siblings) | stamped `{path, bytes, sha256}` — no committed oracle; **required**: supplies the routing-layer order for guide via pairing |

`jpeg.sdc`, `jpeg.guide` (committed_reference), reference JSONs,
PDK LIB/LEF/RCX rules — **not** inputs: no STA runs, no OpenROAD
surfaces, no RC extraction. `docs/e4-guides.md` is cited as the
model specification, not consumed as data.

## Verdict semantics

- `ok` — every committed input present (+oracle matches where
  defined), every upstream file copied and hash-verified.
- `missing` — any required file absent. `artifacts.json` records
  which roots were tried and which manifest entries were absent;
  printed evidence names the upstream probe phases that would
  regenerate them (`flow_probe.sh`, `guide_accuracy_probe.sh`)
  — printed, never executed.
- `mismatch` — any sha256 differs from the census oracle, or the
  two censuses disagree on a shared file's hash. A stale/corrupt
  upstream artifact is a finding, not something to route around.

`extract` writes `skipped.txt` and refuses when the verdict ≠
`ok` — unverified bytes are never parsed. `compare` and `census`
always run as degrade-never-fail projections: `compare` records
`artifacts_verdict` in its payload and reports
`first_blocking_class: artifact_acquisition` (the taxonomy's
first class is reachable only this way — a refused compare
would make it dead code), consuming `extract/` products only
when the verdict is `ok` so a stale extract tree cannot leak
into a bad-verdict comparison. `census` refuses (skipped.txt +
nonzero exit, committed census untouched) when `comparison.json`
is absent/unparsable or was produced under a different artifacts
verdict — it never invents `first_blocking_class` without a
fresh comparison.

## Copy mechanics

- `shutil.copyfile` into
  `runs/guide-optimism-probe/upstream/<group>/…`; staged names
  keep upstream basenames inside per-chain subdirs (`ours/` and
  `ref/` both hold `*.def`/`*.spef` with different content — the
  subdir is load-bearing).
- Source files hashed during root scoring; staged copies re-hashed
  after copying (defense in depth — the staged file is what
  `extract` consumes).
- Total staged volume ≈ 330 MB (dominated by the two 38–44 MB
  routed DEFs and four 45–61 MB SPEFs) — trivial next to the
  gitignored `runs/` tree; hardlinks rejected (a later upstream
  rewrite would silently change inputs; copies freeze verified
  bytes).
- Upstream files opened read-only; nothing in a sibling worktree
  is ever written.
