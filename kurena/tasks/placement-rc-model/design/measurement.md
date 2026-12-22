# placement-rc-model — measurement design

Step 1 convicts (or acquits) the two-error composition at placement
scale. No production change happens until this lands.

## Ground truth — naming correction (critical)

`tests/designs/<d>/<d>.routed.spef` is **not** routed extraction.
`tests/designs/<d>/generate_ref.sh` emits it via OpenROAD's own
`estimate_parasitics -placement -spef_file` — the reference
*placement estimate*. The spec's "jpeg.routed.spef is ground truth"
claim is wrong; the committed file is the thing we are trying to
beat, not the truth.

Real routed extraction (`extract_parasitics`, step 5b):

| design | routed ground truth | availability |
|---|---|---|
| gcd | `tests/designs/gcd/gcd.rcx.spef` | committed |
| picorv32 | `tests/designs/picorv32/picorv32.rcx.spef` | gitignored, present locally (or regenerate via `generate_ref.sh`); the probe surfaces `surfaces/picorv32/{guide_iso,refval}/routed/routed.parasitics.spef` are a valid alternative source |
| jpeg | `../jpeg-guide-accuracy-probe/tests/designs/jpeg/runs/guide-accuracy-probe/surfaces/jpeg/{ours,ref}/routed/routed.parasitics.spef` | sibling-worktree `runs/` (gitignored); regenerate via `tests/designs/jpeg/guide_accuracy_probe.sh artifacts guide-spef surfaces` (container) |

The jpeg surfaces are OpenRCX output on the flow-probe's routed DEFs
— the same source `guide-rc-model` calibrated against
(`measurement.md` there). Two surfaces exist: `ours` (our
place→cts→route chain) and `ref` (OpenROAD chain). Primary join uses
`ours` — it is the chain our flow produces; `ref` is recorded as a
secondary robustness check. The estimator input stays
`jpeg.placed.def` (OpenROAD's placement, gitignored-but-present) —
same pairing the guide calibration used (estimate on one DEF,
per-net totals vs routed SPEF on another; the netlist is identical
and cap ratios are per-net totals, so placement deltas are noise).

## New script: `tests/designs/emit_placement_rc_probe.py`

Host-side stdlib Python + the release binary; no container, no
committed census (outputs under `tests/designs/<d>/runs/placement-rc-probe/`,
gitignored; numbers land in the results shard).

Phases (subcommands, mirroring the `emit_*_probe.py` style):

- `spef <design>` — run
  `target/release/grus-eda sta --lib <sky130 lib> --tlef <nom.tlef>
  --lef <sky130 lef> --def <d>.placed.def --sdc <d>.sdc
  --parasitics placement --spef-out <out>` per design →
  `runs/placement-rc-probe/<d>.placement.spef`. PDK paths resolved
  like `generate_guide_ours_spef.sh` (`$PDK_ROOT`/`~/.ciel`). Missing
  gitignored inputs (`*.placed.def`, `*.rcx.spef`, jpeg surfaces)
  fail loudly with the regeneration command — no silent skips
  (AGENTS.md §2).
- `join <design> [--routed <spef>]` — parse both SPEFs and the
  placed DEF; emit `per_net.<design>.jsonl` +
  `summary.<design>.json` under `runs/placement-rc-probe/`.
- `sta <design>` (secondary axis, cheap) — our `run_sta` twice on the
  same DEF/SDC: `--parasitics placement` vs `--spef <routed spef>` →
  WNS/TNS/endpoint slack deltas. Isolates the parasitic surface with
  our engine on both sides (the flow-probe `shift_ns` analogue).

### Reuse-by-import (no edits to existing harnesses)

`sys.path.insert` `tests/designs/jpeg/` and `import
emit_guide_optimism_probe as optimism` (its module level is
main-guarded and side-effect free; it itself wires
`tests/designs/gf180mcu/` onto `sys.path` for its own imports).
Module-level names available for reuse:

- `optimism.parse_spef(path, chain, stage)` — per-net `*D_NET`
  `cap_pf` totals with `*NAME_MAP` resolution and SPEF-name
  unescaping (`rec["nets"]` entries carry `name`, `cap_pf`). Handles
  both plain names in our emitted SPEF and OpenRCX's escaped names.
- `optimism.parse_routed_def(def_path, chain, context_def,
  flow_census)` — `is_clock` (driver celltype
  `*clkbuf*|*clkinv*|*clkinvlp*|*bufinv*`) and `fanout_pins`. NOTE the
  four-arg signature and its routed-DEF orientation (FOLLOWPIN/net
  shapes): verify it tolerates a placed DEF — the fields we need
  come from standard COMPONENTS/NETS sections. If the `flow_census`
  coupling or shape parsing gets in the way, fall back to a minimal
  local DEF pin parse — do NOT edit the probe file.
- `optimism.fanout_bucket`, `optimism._dist` — bucking/stats helpers.
- `optimism.unescape_guide_name` — module-level alias of
  `gf180mcu/emit_congestion_probe.py`'s unescaper; importable
  directly from there too if cleaner.

### Per-net metrics

For each name-joined net (join key = unescaped SPEF net name):

```
cap_ratio = routed_cap_pf / placement_cap_pf     # >1 = we under-charge
```

Stratify by:

- `net_class`: clock / signal (the `is_clock` rule — pre-CTS the
  clock net is just a high-fanout net, so this measures whether the
  composition still splits by class).
- `fanout_bucket`: the probe's buckets (density proxy — high-fanout
  nets route through congested channels).
- routed-cap magnitude decile (size proxy).

Aggregates: median/mean/p90/max `cap_ratio` overall and per bucket;
`cap_ratio_total = Σ routed / Σ placement` overall and per class —
the guide entry's headline shape.

## Calibration protocol (step 2a only)

Inner loop is host-only, same shape as guide-rc-model:

1. Edit `PlacementCapModel::CALIBRATED` constants →
   `cargo build --release -p grus-eda`.
2. `emit_placement_rc_probe.py spef jpeg` + `join jpeg` → read
   per-class medians and total ratio.
3. Sweep `(α, κ)`: first `κ = 0` to fit `α` on the sparse-wire
   median, then `κ` to close the dense-region gap. Direct SPEF
   sweeps are affordable (jpeg placement SPEF emit is seconds); if a
   candidate grid proves slow, a temporary per-net `(B, S)` feature
   dump may be added behind an env var and removed before commit —
   prefer direct sweeps.
4. **Transfer check before locking:** run `spef`+`join` on gcd and
   picorv32 with the candidate constants — the model must not
   regress them beyond noise (spec acceptance). jpeg-fitted
   constants that break picorv32 are not shippable.
5. Record every failed leg in the results shard (AGENTS.md §2 —
   failed runs stay in the log with root cause).

## Acceptance mapping

| Acceptance item | Where answered |
|---|---|
| Per-net cap ratio jpeg by class + gcd/picorv32 checks | `join` output → results shard |
| Composition exists or not, with numbers | median/total ratios per class + fanout buckets |
| Physically shaped, not uniform | per-bucket table shows the correction concentrates where density is high; `test_placement_coupling_density` unit test |
| Constants recalibrated for placement trees | step 2 sweep on placement SPEFs, not guide constants |
| Guardrails (topology/R/pin-attach untouched) | `test_pd_edge_multiset_vs_placement_spef` edge arm + `test_pd_length_vs_placement_spef` stay green unmodified; `res_ratio`-style check optional in probe |
| Regression tests pass | tests.md inventory |
| Byte-determinism | model.md determinism section + repeated `spef` sha256 |
| No probe-harness/census edits | `git diff` clean on `*.sh`, `emit_*.py`, `*_census.json` |

## Results shard entry

Mirror the guide-rc-model entry (`docs/results/2026-12.md:13836`):
model description with constants, calibration table of failed legs,
before→after probe tables (cap_ratio medians by class, totals,
fanout-bucket shaping), STA-level deltas if the `sta` phase runs,
golden/regression notes, determinism hashes, fail-proof breaks,
acceptance verdicts, caveats.

## Negative-result branch

If step 1 shows the composition does NOT exist at placement scale
(e.g., cap ratios already ~1.0 across classes, or a single scalar
fits everything), the deliverable is:

- the measurement tables in the results shard,
- the reasoning (why placement-scale PD trees differ from guide
  boxes — e.g., single-layer Manhattan already under-charges wire
  length enough that isolated-wire caps land near routed totals),
- NO production change; `estimate_placement_parasitics` stays as-is,
- the two-pass refactor is NOT landed (no reason to churn hot code
  for a null result).

The skeleton refactor is only justified once step 1 convicts — keep
steps.md's ordering strict: measure → decide → implement.
