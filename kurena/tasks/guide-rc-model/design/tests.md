# guide-rc-model — Tests & goldens

## Unit tests (`parasitics.rs` `#[cfg(test)]`)

Synthetic `guide_tech()`/`guide_design()` fixtures (4×3 GCell grid,
li1/met1/met2, `via_res_ohm_above = [9.3, 4.5, 0.0]`). Because the
density field is built from `net_boxes` and fixtures box a single net,
leave-one-out leaves `ρ̂ = 0` → coupling term is exactly 0 in all
existing single-net tests; they isolate the α and via-cap terms.

**Expected-value updates** — three tests assert exact
`total_wire_cap_pf` and must be recomputed from the new formula
(`α·(wire+pin caps) + n_true_vias·C_via`; coupling = 0 by
leave-one-out):

- `test_guide_straight_strip_rc` (~line 2100): `6.8e-5` → recompute.
  Note the li1/met1 stub pair becomes a via → +`C_via`.
- `test_guide_via_transition` (~2151): `6.4e-5` → recompute; this
  fixture has multiple cross-layer vias (li1→m1, m1→m2 ×2) — good
  incidental via-cap coverage, but see the dedicated test below.
- `test_guide_island_dead_semantics` (~2199): `4.8e-5` → recompute;
  the dead li1 stub is a same-layer self-loop → **no** via cap (the
  `l0 != l1` guard is what keeps it out — assert this implicitly via
  the recomputed total).

**Unchanged structural tests** (verify, don't assume):
`test_guide_pin_pair_one_gcell`, `test_guide_parasitics_spef_round_
trip`, `test_guide_parasitics_no_dead_ports_or_multi_node_islands`,
`test_guide_skips`, `test_resolve_guide_nets`, `test_spef_dead_
component_pin`, `test_spef_parasitics_accepts_openroad_guide_spef`,
all placement/SPEF tests — none depend on cap magnitudes.

**New tests to add**:

1. `test_guide_via_cap` — a fixture with a known cross-layer via
   count; assert `total_wire_cap_pf` exceeds the α-scaled
   wire+pin-only expectation by exactly `n_vias · C_via` (compute
   both sides from the consts, not hard-coded pF). Also assert a
   same-layer zero-length stub contributes **no** via cap.
2. `test_guide_coupling_density` — two nets whose boxes share GCells:
   the shared-region net's caps exceed the same net boxed alone
   (leave-one-out: alone → `ρ̂=0` → no coupling; together → coupling
   > 0). Assert the delta equals `κ·Σ(len/2·ρ̂)` recomputed by hand
   for the tiny fixture, or at minimum `> 0` and deterministic.
3. `test_guide_parasitics_deterministic` — already exists; it now
   also guards the density pre-pass ordering (HashMap `own` maps are
   query-only). No change needed; confirm it still passes.

## `guide_caps_match` — intentional supersession

`test_gcd_guide_parasitics_match_openroad` /
`test_picorv32_guide_parasitics_match_openroad` (via
`guide_caps_match`, ~line 2505) assert per-net `total_wire_cap_pf`
== OpenROAD `estimate_parasitics -global_routing` caps.txt within
`max(5%, 1 fF)`. **This gate is intentionally abandoned**: the ticket's
purpose is to stop reproducing OpenROAD's guide RC and instead match
routed extraction. Rewrite `guide_caps_match` as a model-invariant
guard, keeping the harness (parse guide → resolve → estimate → join
vs `*.guide.caps.txt`):

- Keep `missing == 0` (every reference net must still get a tree —
  topology coverage is unchanged).
- Keep the diagnostic print (sums, rel-diff median/p90/max).
- Replace the per-net 5%/1 fF assertion with documented bands measured
  after calibration: `sum_ours/sum_ref` within a recorded band
  (e.g. ±15% of the measured ratio) and per-net rel-diff median/p90
  within recorded bands — wide enough to never flake, tight enough to
  catch a broken term (e.g. κ off by 10×, α sign error). Record the
  measured values in the test comment citing the results entry.
- Rename tests to `test_<d>_guide_parasitics_model_invariants` (or
  keep names with an updated doc comment — implementer's choice;
  prefer rename so the old equivalence claim isn't resurrected).

Rationale to document in the comment + e4-guides §10: OpenROAD's
`-global_routing` cap is the *old* target; the new target is routed
extraction, gated by the probe harnesses. The caps.txt files stay
committed as the sanity anchor.

## E2E goldens (`tests/designs/`)

Committed vs git-ignored (verified `git check-ignore`/`git ls-files`
at planning time):

- **Committed**: `gcd.guide.ours.spef` (~240 KB),
  `gcd.guide.sta.reference.json` (~50 KB), both `*.guide.caps.txt`
  (OpenROAD caps goldens — unchanged inputs).
- **Git-ignored**: `picorv32.guide.ours.spef` (~8 MB),
  `picorv32.guide.sta.reference.json`, `runs/guide-check/*.guide`.
  Regenerate locally so the picorv32 STA tests read fresh artifacts;
  nothing commits.

Regenerate, in order (release binary required):

1. `tests/designs/generate_guide_ours_spef.sh gcd` and `... picorv32`
   → rewrites `<d>.guide.ours.spef` (committed for gcd, git-ignored
   for picorv32) plus the gitignored `runs/guide-check/<d>.ours.guide`
   (route --guide-out; router untouched → should be byte-identical,
   verify anyway).
2. Step 9c of `tests/designs/gcd/generate_ref.sh` and
   `tests/designs/picorv32/generate_ref.sh` → rewrites
   `<d>.guide.sta.reference.json`. Requires the container. Per
   AGENTS.md §7.9, running only the steps through 9c is acceptable if
   named in the commit message; the `guide_spef` and
   `guide_ours_readback` blocks must come out **byte-identical**
   (OpenROAD side + guide topology unchanged) — verify with `git
   diff` on the committed gcd JSON; only `guide_ours_spef` (OpenSTA
   reading our new SPEF) should move. For picorv32 diff the
   regenerated JSON against its pre-regen copy the same way. If
   another block moves, stop and investigate — that would mean the
   guide file or OpenROAD environment drifted.

## Tolerance re-pins (`sta/analysis/tests.rs`)

- `test_<d>_guide_sta_matches_opensta` compares our STA on the new
  SPEF vs the `guide_spef` block (OpenSTA on OpenROAD's *old-model*
  SPEF). Divergence grows **by design** — our model now intentionally
  differs from OpenROAD's guide estimate. After golden regen, run the
  tests, record the new residuals, and re-pin `GCD_GUIDE` /
  `PICORV32_GUIDE` floors **only upward as measured**, with comments
  citing the results entry and naming the cause ("guide RC model now
  calibrated to routed extraction; residual vs OpenROAD's
  -global_routing model is intentional"). Never loosen beyond the
  measured value; never tighten without measurement.
- `test_<d>_guide_spef_engine_residual` (`*_GUIDE_ENGINE` floors):
  golden regen keeps the engine gap ~unchanged — verify, re-pin only
  if measured drift demands, same comment rule.
- `test_<d>_guide_sta_decomposition` is print-only — check its axis
  table still tells a coherent story (parasitics axis may shift).

## Fail-proof record (AGENTS.md §7.7)

After implementation, break each new term once and confirm the right
test goes red, then restore:

- α → 1.0: exact-cap unit tests + `guide_caps_match` band fail.
- `C_via` → 0: `test_guide_via_cap` fails.
- κ → 0 or density field zeroed: `test_guide_coupling_density` fails.
- Density leave-one-out removed (self-coupling): the coupling test's
  delta changes → fails if asserted exactly; if only `> 0` asserted,
  tighten the assertion first.

Record each break/restore in the commit message or results entry.

## Verify lanes

The spec has no `## Verify` section → all configured lanes run:
`test-workspace` (`cargo test --workspace --profile verify`),
`clippy -D warnings`, and `sta-regression`
(`cargo test --release -p grus-eda-core sta` — the heavy STA suite
including the golden tests above; needs the container for any
OpenSTA-dependent paths it exercises — it ran for prior STA tickets).
