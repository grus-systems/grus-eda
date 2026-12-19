# pico-placement-probe — design overview

Measurement-only isolation of the **placement main effect** plus a direct
**pre-routing placement-quality comparison** on sky130 `picorv32`. No
production code changes, no tuning, no fixes for whatever the
measurements reveal.

## Why this probe exists

The sibling `pico-flow-ablation-probe` (committed
`tests/designs/picorv32/flow_ablation_probe_census.json`) decomposed the
+20,282.66 µm routed-wirelength gap between the full-grus-eda and
pure-OpenROAD chains into:

- guide effect −4,965.145 µm (grus-eda's guides route *shorter* on
  identical input),
- cts effect +1,616.495 µm (8%),
- residual +23,631.31 µm (116.5% of the total) — placement plus all
  interaction terms, unmeasured (the committed census records this
  under `decomposition.caveat` as `main_effects_only`).

Guide generation and CTS are exonerated; the gap lives in placement or
its interactions with downstream stages. This probe adds the missing
recombination — **chain-P: grus-eda `place` → TritonCTS
`clock_tree_synthesis` → OpenROAD `detailed_placement` →
`global_route` → `detailed_route`** — so the placement main effect can
be measured directly (chain-P minus committed chain-refval, per
metric), and the interaction magnitude recovered by subtraction
(ablation residual − placement main effect) under an explicit
additivity caveat. Part 2 compares the two pre-CTS placements
directly, before routing muddies the signal.

## Verified starting facts (checked against committed artifacts)

- **Byte-determinism of the comparison path is proven.** chain-refval
  in the ablation probe reproduced the committed reference numbers
  down to the routed DEF sha256 (`decomposition.metrics.*.committed_delta_check.match
  == true`, `drift` section). Reusing committed baselines with
  provenance recorded is therefore justified — **no baseline re-runs**.
- **Committed baselines** (read-only, sha256-pinned as
  `committed_oracle` inputs):
  - `flow_ablation_probe_census.json` — driving baseline: chain-refval
    routed/analysis values (`comparison.metrics.*.refval`,
    `routing.refval.wirelength_um`), decomposition residuals
    (`decomposition.metrics.*.residual`), delta units.
  - `flow_integration_probe_census.json` — sibling census: input
    sha256 oracles (`inputs.files[].sha256`), place-reproducibility
    reference (`hpwl.ours.*`, `hpwl.ref_recomputed.*`), committed
    place-DEF sha256 `a6d00d56f7908f49…`.
  - `picorv32.reference.json` / `picorv32.cts.reference.json` — DEF
    header content oracles and the CTS comparison target.
- **Committed inputs** (sha256-verified, hard failure on mismatch):
  `picorv32.floorplan.def` (`4d76a3a1…`, consumed by `place`),
  `picorv32.placed.def` (`538df08e…`, consumed by the quality `ref`
  leg), `picorv32.cts.sdc` (`8cec2422…`, consumed by route-p/analyze),
  `picorv32.sdc` (`9aec84e0…`, consumed by cts-p and both quality legs —
  **not recorded in any committed census**, so its sha256 is pinned as
  an authoring-time constant in the emitter; see harness.md),
  `picorv32.cts.def` (`59556c0c…`, provenance only).
- **TritonCTS invocation is pinned verbatim** from
  `tests/designs/generate_cts_ref.sh` step A: `read_sdc
  picorv32.sdc` (the *unpropagated* constraint set — `picorv32.cts.sdc`
  is only for post-CTS STA), `clock_tree_synthesis -root_buf
  sky130_fd_sc_hd__clkbuf_16 -buf_list "sky130_fd_sc_hd__clkbuf_8
  sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2" -wire_unit 20`,
  `repair_clock_nets`, `set_wire_rc -layer met2`,
  `estimate_parasitics -placement`, the full report surface, the
  inserted-instance census, `write_def`.
- **grus-eda `place` invocation is pinned verbatim** from the sibling
  probe's `emit place`-equivalent (`efi._run_place`): `grus-eda place
  --tlef <nom.tlef> --lef <cell lef> --def picorv32.floorplan.def
  --out-def <path> --target-density 0.55`, zero other overrides.
- **Reverse-direction composition is untested**: grus-eda CTS consuming
  grus-eda placement works (chain-cts-iso), but whether TritonCTS
  accepts grus-eda's placement is itself pre-registered question 1.
  The census answers it explicitly with evidence; failure records a
  blocking class, never silent degradation.
- **Container discipline** (inherited): image
  `ghcr.io/librelane/librelane:3.0.16`, repo at `/work`, PDK at
  `/pdk/sky130A`, `openroad -no_init -no_splash`, one physical line
  per Tcl command, `== 0` not `![]` (history expansion on stdin),
  `DP_BEGIN`/`DP_END` + `DRT-BEFORE`/`DRT-TIME` marker grammar.

## Phase flow

```
artifacts (host)  pin + verify every committed input; verdict gate
place     (host)  cargo build -p grus-eda; emit place -> place/place.json
                  + place/picorv32.place.def
cts-p     (cont)  staged byte-copy of place.def -> one openroad process:
                  TritonCTS leg (generate_cts_ref.sh step A verbatim
                  modulo DEF/SDC/output paths) -> picorv32.cts.p.def +
                  cts_census.txt + cts_scalars.tcl
route-p   (cont)  staged byte-copy of cts.p.def -> one openroad process:
                  identical chain-refval skeleton (DP_BEGIN/DP_END +
                  write_def legalized + caught check_placement ->
                  global_route -congestion_iterations 100 -guide_file
                  -> detailed_route/check_antennas/write_def tail)
                  -> picorv32.drt.p.def + guide + DRC + antenna
quality   (cont)  two legs, one openroad process each:
                  ours = staged place.def, ref = staged committed
                  placed.def -> nets.tsv (per-net HPWL + is_clock) +
                  insts.tsv (per-instance bbox) + quality_scalars.tcl
analyze   (cont)  staged byte-copy of drt.p.def -> the identical
                  dual-process analyze_a/analyze_b Tcl pair
compare   (host)  parse every capture -> compare/comparison.json
                  (chain records, placement main effect, interaction
                  arithmetic, Part-2 aggregations, blocking class)
census    (host)  emit committed placement_probe_census.json
```

`all` runs the phases in order; each phase is also individually
re-runnable. Large outputs stay under gitignored
`tests/designs/picorv32/runs/placement-probe/`; the census is the only
committed result.

## Pre-registered questions → evidence map

| # | Question | Evidence in census |
|---|----------|--------------------|
| 1 | Does TritonCTS accept grus-eda's placement, and with what buffer census/depth/tree? | `chains.cts_p.tritoncts_acceptance` + `chains.cts_p.cts` (same field set as `picorv32.cts.reference.json`) + `chains.cts_p.cts_comparison` vs committed reference |
| 2 | Routed chain-P vs committed chain-refval per metric | `comparison.metrics.{placement_surface,routed_surface,wirelength_um}` (`p` vs `refval_committed` + `placement_main_effect`) |
| 3 | Interaction magnitudes | same block: `ablation_residual` + `interaction` per metric, additivity caveat |
| 4 | Per-net HPWL distribution — uniform or concentrated? | `quality.per_net_hpwl` (totals, delta, distribution summary, worst nets, clock/signal split, concentration shares) |
| 5 | Bin-density structure / hotspots | `quality.bin_density` (per-bin utilization both legs, max/mean, bins above ref max, hotspot bins) |
| 6 | `detailed_placement` displacement on chain-P post-CTS | `displacement.p` (DP_BEGIN/DP_END census, same parser as siblings) |
| 7 | Runtimes of every stage | `comparison.runtimes` flat map + per-stage `runtime_s`/`runtime_ms` |

## Honesty rules (inherited, restated)

- Missing or mismatched pinned input → `artifact_acquisition` block,
  hard failure. The probe **never regenerates** reference artifacts
  (`generate_ref.sh`, `generate_cts_ref.sh`, etc. are never invoked).
- A failed/skipped stage leaves failure-shaped captures; stale outputs
  are invalidated before every phase attempt (see harness.md).
- First blocking class is classified from evidence in a fixed order;
  `none` only when every required stage completed.
- Committed-baseline values are labeled `refval_committed` /
  `ablation_residual` with `driving_baseline` provenance — never
  merged into this probe's measured fields.
- The interaction arithmetic carries its additivity caveat verbatim
  per metric; it is subtraction, not a re-measurement of interactions.
- `runs/` is gitignored; `placement_probe_census.json` is the only
  committed result and stays well under 1 MB.

## Files

- `tests/designs/picorv32/emit_placement_probe.py` — emitter:
  `artifacts`, `place`, `compare`, `census` subcommands; all parsing,
  aggregation, baseline arithmetic, census emission.
- `tests/designs/picorv32/placement_probe.sh` — phase driver + Tcl
  writers + container re-exec + invalidation.
- `tests/designs/picorv32/placement_probe_census.json` — committed
  census (emitted by `census`).
- `tests/designs/picorv32/runs/placement-probe/` — gitignored working
  record (`compare/comparison.json` is the full working comparison).
- `docs/results/<YYYY-MM>.md` — monthly shard entry recording the
  measurement (including any failed/divergent runs).
- `docs/results.md` — index line for the shard entry.
- `docs/benchmarks.md` — stage runtimes, if captured.
- `tests/designs/README.md` — picorv32 probe index paragraph.
- `kurena/tasks/pico-placement-probe/design/` — these documents.
