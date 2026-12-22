# jpeg-guide-accuracy-probe — Upstream artifact acquisition

The spec requires: "check whether the flow probe's run artifacts
survive on the driving host and only re-run what is missing". At
planning they **all survive** in sibling worktrees (verified —
see overview.md). The `artifacts` phase therefore implements
acquisition-by-copy: resolve a source root per design,
sha256-verify every required file against the sha256 recorded in
the *committed* source census, copy the verified files into this
probe's scratch, and refuse downstream phases on
`missing`/`mismatch`. It never re-runs an upstream stage and
never regenerates a reference artifact.

## Source roots

Each design's artifacts come from exactly **one** worktree root.
Resolution is per-design (jpeg and picorv32 may resolve to
different roots — they are different source probes):

Candidate roots, in order:

1. `$GUIDE_ACCURACY_UPSTREAM_ROOT` — optional override; a
   directory containing `tests/designs/...` (used for tests and
   for hosts where the worktrees were cleaned).
2. Every `git worktree list --porcelain` entry (parsed
   host-side), including this worktree — the probe's own
   `runs/` is empty by construction, so self-resolution simply
   finds nothing and moves on.

For design `jpeg` the required prefix is
`tests/designs/jpeg/runs/flow-probe/`; for `picorv32` it is
`tests/designs/picorv32/runs/flow-ablation-probe/`.

A candidate root is scored per manifest file as
`present`/`sha256_match`/`sha256_mismatch`. A root is
**eligible** for a design only when every manifest file is
present AND every sha256 matches the committed census — copies
are verified *before* staging, not after, so a corrupt or stale
sibling worktree is skipped rather than poisoning the run.
The first eligible root in candidate order wins and is
recorded as `upstream.<design>.source_root` +
`source_worktree`; every rejected root's per-file verdicts are
recorded as evidence.

Verdict contribution per design:

- some root eligible → copy its files, `ok`;
- no eligible root, but ≥1 root had all files present with ≥1
  hash mismatch → `mismatch` (corrupt/stale upstream found —
  a finding, recorded with the offending hashes);
- otherwise → `missing` (no complete upstream set anywhere).

Observed at planning (not hardcoded — resolution is dynamic):
jpeg → `.kurena/wt/jpeg-flow-probe`, picorv32 →
`.kurena/wt/pico-flow-ablation-probe`.

## jpeg manifest (source census: `tests/designs/jpeg/flow_probe_census.json`)

Expected sha256 is read from the committed census at artifacts
time — the census is the single source of truth, no duplicated
constants (same discipline as the ablation probe's oracle
resolution).

| staged copy (`runs/guide-accuracy-probe/upstream/jpeg/…`) | upstream path under `…/runs/flow-probe/` | census JSON path → field |
|---|---|---|
| `ours/jpeg.cts.legalized.def` | `chain-ours/dp/jpeg.cts.legalized.def` | `displacement.ours.legalized_def.sha256` (`76ed768b…`) |
| `ours/jpeg.ours.guide` | `chain-ours/route/jpeg.ours.guide` | `guides.ours.sha256` (`b71c2eea…`) |
| `ours/jpeg.drt.ours.def` | `route-ours/jpeg.drt.ours.def` | `routing.ours.outputs.routed_def.sha256` (`d0d7b0dd…`) |
| `ref/jpeg.cts.legalized.def` | `chain-ref/jpeg.cts.legalized.def` | `displacement.ref.legalized_def.sha256` (`ad9abd5b…`) |
| `ref/jpeg.ref.guide` | `chain-ref/jpeg.ref.guide` | `guides.ref.sha256` (`f4231420…`) |
| `ref/jpeg.drt.ref.def` | `chain-ref/jpeg.drt.ref.def` | `routing.ref.outputs.routed_def.sha256` (`eb797f20…`) |

Staged names keep the upstream basenames inside per-chain
subdirs — `ours/` and `ref/` both contain a
`jpeg.cts.legalized.def` with *different* content, so the
subdir is load-bearing. The emitter records per file
`{upstream_path, staged_path, bytes, sha256_expected,
sha256_source, sha256_staged, match}` — the source hash is
computed during root scoring, the staged hash after copying
(defense in depth: the staged file is what surfaces consume).

Derived product (regenerated, not copied):
`derived/jpeg.cts.sdc` = `jpeg.sdc` bytes +
`set_propagated_clock [get_clocks core_clk]\n` — the
`emit_flow_probe.py::_derive_cts_sdc` recipe, re-implemented
locally (~10 lines; the sibling function is bound to its own
module constants). Expected sha256 comes from
`inputs.derived.sha256` (`adb13738…`); a mismatch means the
committed `jpeg.sdc` drifted → `mismatch` verdict.

## picorv32 manifest (source census: `tests/designs/picorv32/flow_ablation_probe_census.json`)

| staged copy (`…/upstream/picorv32/…`) | upstream path under `…/runs/flow-ablation-probe/` | census JSON path → field |
|---|---|---|
| `legalized.def` (shared by both chains) | `chain-refval/picorv32.legalized.def` | `chains.refval.legalized_def.sha256` (`b35736a2…`) |
| `refval/picorv32.refval.guide` | `chain-refval/picorv32.refval.guide` | `chains.refval.guide.sha256` (`9d61a228…`) |
| `refval/picorv32.drt.refval.def` | `chain-refval/picorv32.drt.refval.def` | `routing.refval.outputs.routed_def.sha256` (`64d76b6d…`) |
| `guide_iso/picorv32.guiso.guide` | `chain-guide-iso/guide/picorv32.guiso.guide` | `chains.guide_iso.composition_hashes.guide_out.sha256` (`734aff39…`) |
| `guide_iso/picorv32.drt.guiso.def` | `route-guide-iso/picorv32.drt.guiso.def` | `routing.guide_iso.outputs.routed_def.sha256` (`fd3e0df0…`) |

The shared `legalized.def` is staged once at
`upstream/picorv32/legalized.def`; both picorv32 guide surfaces
point at the same file — the composition link is recorded as
`guide_input.sha256 == legalized.sha256` evidence (the ablation
census already proves it; we re-verify the bytes).

## Committed-input pinning (same `artifacts` phase)

| input | oracle |
|---|---|
| `tests/designs/jpeg/jpeg.sdc` | sha256 vs flow census `inputs.files[key=jpeg.sdc].sha256` (`7e968b71…`) — the derived-SDC recipe depends on it |
| `tests/designs/jpeg/flow_probe_census.json` | presence + parses; it IS the jpeg oracle |
| `tests/designs/picorv32/flow_ablation_probe_census.json` | presence + parses; it IS the picorv32 oracle |
| `tests/designs/picorv32/picorv32.cts.sdc` | sha256 vs ablation census `inputs.files[key=picorv32.cts.sdc].sha256` (`8cec2422…`) |
| `tests/designs/jpeg/jpeg.reference.json`, `jpeg.sta.reference.json` | presence only (oracles for context; not consumed by surfaces) |
| 4 sky130 PDK files (`~/.ciel/sky130A` → LIB/TLEF/LEF/RCX rules) | stamped `{path, bytes, sha256}` — no committed oracle, same as every sibling probe |

`jpeg.guide` (committed_reference) and `picorv32.guide` are
**not** inputs — see overview.md "Explicitly not run".

## Verdict semantics

- `ok` — every committed input present (+oracle matches where
  defined), every upstream file copied and hash-verified, derived
  SDC hash-verified.
- `missing` — any required file absent (committed input, census,
  or a complete upstream root). `artifacts.json` records which
  roots were tried and which manifest entries were absent; the
  printed evidence names the upstream probe phases that would
  regenerate them (`flow_probe.sh` / `flow_ablation_probe.sh`
  phase lists) — printed, never executed.
- `mismatch` — any sha256 differs from the census oracle.
  Downstream phases
  (`guide-spef`, `surfaces`, `compare`, `census`) write
  `skipped.txt` and refuse — a stale/corrupt upstream artifact
  is a finding, not something to silently re-route around.

## Copy mechanics

- `shutil.copyfile` (not copy2 — mtime is irrelevant; content is
  everything) into `runs/guide-accuracy-probe/upstream/<design>/…`.
- Source files are hashed during root scoring; staged copies
  are re-hashed after copying. A staged hash differing from the
  verified source hash is impossible in practice but still
  checked — the staged file is what surfaces consume.
- Total staged volume ≈ 130 MB (dominated by the four routed
  DEFs) — trivial next to the gitignored `runs/` tree; hardlinks
  rejected (a later upstream rewrite would silently change our
  inputs; copies freeze the bytes we verified).
- Upstream files are opened read-only; nothing in a sibling
  worktree is ever written.
