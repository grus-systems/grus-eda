# guide-rc-model — Measurement

How the model is calibrated and how the before/after evidence is
produced. "Before" numbers are the committed census baselines below;
"after" numbers come from fresh probe legs in this worktree's
`tests/designs/jpeg/runs/` (gitignored) — no committed census JSON is
modified.

## Baseline (committed, before)

`tests/designs/jpeg/guide_accuracy_probe_census.json`
(`designs.<d>.chains.<c>.guide_vs_routed.max_slack_ns.abs.median`):

| chain | median \|max slack err\| (ns) | n |
|---|---:|---:|
| jpeg.ours (our guide+RC→SPEF→OpenSTA vs our routed) | **41.549684** | 4467 |
| jpeg.ref (OpenROAD guide, control) | 67.8218 | — |
| picorv32.guide_iso (our chain) | **0.919488** | — |
| picorv32.refval (OpenROAD chain, control) | 1.877221 | — |

`tests/designs/jpeg/guide_optimism_probe_census.json`
(`chains.ours.*`, jpeg only):

| metric | clock | signal | all |
|---|---:|---:|---:|
| `q4_rc.cap_ratio` median (routed/guide) | **1.305874** | **0.879608** | 0.887548 |
| `q4_rc.res_ratio` median | 0.732393 | 0.647231 | 0.649926 |
| `q3_vias.via_ratio` median | 1.538462 | 1.833333 | 1.8 |
| `q3_vias.via_delta` median | +7 | +2 | +2 |
| `q1_wirelength.wl_ratio` median | 1.069324 | 0.930435 | 0.938551 |

Ref-chain rows (`chains.ref.*`) are the OpenROAD-engine control —
they must reproduce identically after our change (our code is not in
that path); a moved ref number means the harness/environment drifted,
not the model.

## Prerequisites

- `cargo build --release -p grus-eda` (the probe's `guide-spef` phase
  builds it anyway; pre-building makes iteration faster).
- PDK at `~/.ciel` (`sky130A` libs.ref tree).
- Container for `surfaces`: colima running
  (`mise exec docker-cli@latest colima@latest lima@latest -- colima
  start --memory 12 --cpu 8`) with image
  `ghcr.io/librelane/librelane:3.0.16`.
- Upstream probe artifacts resolve from sibling worktrees via
  `git worktree list` — `.kurena/wt/jpeg-flow-probe` and
  `.kurena/wt/pico-flow-ablation-probe` must exist (they do).

## Inner calibration loop (no container)

Iterate constants without the ~80 s container phase:

1. Edit constants in `parasitics.rs`; `cargo build --release -p
   grus-eda`.
2. Emit the guide SPEF for jpeg.ours exactly as the probe does —
   staged inputs land under
   `tests/designs/jpeg/runs/guide-accuracy-probe/upstream/` after the
   probe's `artifacts` phase has run once (or stage them by hand per
   `emit_guide_accuracy_probe.py::_grus_spef_inputs`):

   ```
   target/release/grus-eda sta --lib <lib> --tlef <tlef> --lef <lef> \
     --def runs/guide-accuracy-probe/upstream/jpeg/ours/jpeg.cts.legalized.def \
     --sdc runs/guide-accuracy-probe/derived/jpeg.cts.sdc \
     --parasitics guide \
     --guide runs/guide-accuracy-probe/upstream/jpeg/ours/jpeg.ours.guide \
     --spef-out /tmp/jpeg.guide.spef
   ```

3. Join per-net `*D_NET` caps against the routed SPEF
   (`runs/guide-accuracy-probe/surfaces/jpeg/ours/routed/
   routed.parasitics.spef` — produced once by the surfaces phase and
   stable across iterations since routing is untouched). Node caps =
   3-field `*CAP` entries, coupling = 4+-field entries; `*NAME_MAP`
   resolves `*N` aliases. ~20 lines of stdlib Python (prototype used
   during planning). Bucket by the probe's clock rule (`clkbuf`/
   `clkinv` cell names → net's driver cell) or simply net-name regex
   for iteration speed.
4. Target shape: clock cap_ratio → ~1.0, signal cap_ratio → ~1.0–1.1
   (not below its current 0.88 median by much), and the **spread** of
   per-net ratios should widen with density — that is the evidence
   the shaping term works, not just the median.

Only when the per-net shape looks right, run the full probe chain
below for the authoritative numbers.

## Full probe protocol (fresh legs)

Run in this order, in this worktree:

```bash
# 1. Accuracy probe — full chain. The census phase MUST run: it
#    rewrites guide_accuracy_probe_census.json on disk with the fresh
#    spef_sha256 that the optimism probe's oracle check requires.
tests/designs/jpeg/guide_accuracy_probe.sh artifacts guide-spef surfaces compare census

# 2. Optimism probe — artifacts verifies the fresh SPEFs against the
#    refreshed (uncommitted) accuracy census; extract+compare produce
#    the fresh cap/res/via/wl ratios. SKIP the census phase: it would
#    rewrite the committed guide_optimism_probe_census.json.
tests/designs/jpeg/guide_optimism_probe.sh artifacts extract compare
#    (equivalently: all phases except census —
#     artifacts extract compare; do NOT pass 'census' or 'all')
```

Why the census dance is required and safe:

- `emit_guide_optimism_probe.py` upstream group `accuracy` verifies
  `spef/jpeg.ours.guide.spef` sha256 against
  `designs.jpeg.chains.ours.surfaces.guide.spef_sha256` in
  `guide_accuracy_probe_census.json`. A changed RC model → new SPEF →
  new sha → without a refreshed census the optimism `artifacts`
  verdict is `mismatch` and extract/compare skip.
- The accuracy `census` phase is pure projection of
  `compare/comparison.json` → it carries no hand-authored numbers;
  running it locally only refreshes the oracle fields
  (`spef_sha256`, surface scalars, endpoint distributions).
- `guide_optimism_probe.sh`'s own `census` phase is skipped so
  `guide_optimism_probe_census.json` is never rewritten.
- **Before committing**: `git checkout --
  tests/designs/jpeg/guide_accuracy_probe_census.json`. The committed
  census remains the "before" record (same convention as
  cts-drive-strength, which skipped census phases entirely). `git
  status` must show no `*_census.json` modifications.
- Note: after merge, a *fresh* full probe run regenerates both
  censuses consistently (guide-spef rebuilds the SPEF, surfaces
  re-measure, census records the new sha) — committed-census staleness
  between runs is the repo's normal probe lifecycle.

Optional belt-and-suspenders: `GUIDE_OPTIMISM_UPSTREAM_ROOT=<this
worktree>` forces this worktree first in `candidate_roots()`; sibling
worktrees holding the OLD accuracy runs score `sha256 mismatch`
against the refreshed census and are ineligible anyway, so this is
not strictly required — set it if resolution surprises appear.

## Metrics to extract (after)

From `runs/guide-accuracy-probe/compare/comparison.json` (same JSON
paths as the census projection):

- `designs.jpeg.chains.ours.guide_vs_routed.metrics.
  max_slack_ns.abs.median` — the headline jpeg number (baseline
  41.549684).
- `designs.picorv32.chains.guide_iso.guide_vs_routed.metrics.
  max_slack_ns.abs.median` — picorv32 non-regression (baseline
  0.919488; refval 1.877221 is the engine-context anchor).
- Sanity: `jpeg.ref` (67.8218) and `picorv32.refval` must reproduce
  within run-to-run noise — they share no code path with the change.
- `guide_vs_routed` also carries `max_arr_ns`, `min_arr_ns`,
  `min_slack_ns`, WNS/TNS deltas, `pins` pairing — record median/p90
  for `max_slack_ns` and note endpoint pairing stayed 100%.

From `runs/guide-optimism-probe/compare/comparison.json` (same paths
as `chains.ours.*` in the census):

- `q4_rc.cap_ratio.by_class.{clock,signal}.median` — clock must move
  toward 1.0; signal must not move materially below 0.879608.
- `q4_rc.res_ratio.*` — guardrail: must stay ≈ 0.65–0.73 (unchanged by
  construction; a moved value means R was touched).
- `q3_vias.via_ratio`/`via_delta`, `q1_wirelength.wl_ratio` —
  guardrails: topology untouched → must reproduce baseline
  (1.54/1.83, +7/+2, 1.069/0.930).
- `chains.ref.*` — OpenROAD control, must reproduce.
- Per-net JSONLs (`per_net.ours.jsonl`) — optional deeper cut:
  cap_ratio vs density correlation is the shaping evidence; quote the
  correlation or a bucketed table in the results entry.

## Acceptance mapping

| acceptance criterion | evidence |
|---|---|
| jpeg median \|max slack err\| improves materially | accuracy comparison.json, before/after table |
| clock cap_ratio → ~1.0 | optimism q4_rc.cap_ratio.by_class.clock |
| signal cap_ratio shaped, not inflated | optimism q4_rc.cap_ratio.by_class.signal + per-net spread |
| res / via-count / wl ratios not regressed | optimism q4_rc.res_ratio, q3_vias, q1_wirelength |
| picorv32 non-regression | accuracy picorv32.guide_iso median vs 0.919488 |
| clock/signal asymmetry respected | no clock-aware code; density shaping only — state explicitly |
| byte-determinism | two `grus-eda sta --spef-out` runs → identical sha256 (guide-spef phase already reruns; also `test_guide_parasitics_deterministic`) |
| no harness/census changes | `git status` clean for `*.sh`, `emit_*.py`, `*_census.json` |

## Results-shard entry (`docs/results/2026-12.md`)

Dated `## 2026-12-XX — guide-rc-model:` entry in the established
verbose style (see the `jpeg-guide-accuracy-probe` /
`cts-drive-strength` entries): model summary, calibrated constant
values with one-line rationale each, before/after tables for every
metric above, what was not run, runtime notes, and the explicit
acceptance-criteria verdicts. Update `docs/results.md`: month count
(111 → 112) and prepend the latest-entry bullet.
