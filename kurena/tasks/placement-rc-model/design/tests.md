# placement-rc-model — test plan

Two classes of work: (a) re-point the OpenROAD-equivalence evidence
to the `NEUTRAL` model so it survives the intentional calibrated
divergence, (b) pin the calibrated model with new goldens and
unit tests. Only runs if measurement convicts; the negative-result
branch touches no tests.

## Affected-test inventory

| Test | File | Disposition |
|---|---|---|
| `test_pd_edge_multiset_vs_placement_spef` | `sta/parasitics.rs:1582` | **Split.** Edge-length multiset arm uses `build_pd_points` directly — untouched, stays green (this IS the topology guardrail). Cap-multiset arm calls `build_net_tree` — re-point to `NEUTRAL` + empty density; `expected_cap_mismatches` (ibex 8, jpeg 1) stays valid because NEUTRAL reproduces today's caps bit-exactly. |
| `test_pd_vs_spef_parasitics_agree` | `sta/parasitics.rs:1726` | Re-point `build_net_tree` calls to `NEUTRAL` — per-pin Elmore ≤1e-5/5e-3 ns vs `*.routed.spef` is tree-equivalence evidence, not cap-model evidence. Comment updated: proves PD tree ≡ OpenROAD tree; shipped caps intentionally differ. |
| `test_pd_length_vs_placement_spef` | `sta/parasitics.rs:1826` | Unchanged — length only, no caps. |
| `test_write_spef_round_trip_*` | `sta/parasitics.rs:~1955,2013` | Unchanged — self-consistent round-trip under CALIBRATED. |
| `test_placement_vs_spef_sta_agree` | `sta/analysis/tests.rs:586` | Re-point `estimate_placement_parasitics` → `estimate_placement_parasitics_with_tree_model(..., NEUTRAL)`. Its premise ("placement_rc and placed_spef measure the same residual") dies under CALIBRATED; under NEUTRAL it still proves our STA on PD trees ≡ SPEF readback. Doc comment rewritten accordingly — **revision-2 follow-up:** the shipped comment still claims it "licenses `AES_PLACEMENT`/`IBEX_PLACEMENT` sharing the SPEF tolerances", which is false post-re-pin; correct it per revision-2.md item 2, plus the same-class stale comments on the aes/ibex/jpeg/gcd `*_placement_rc_matches_opensta` tests. |
| `test_{gcd,picorv32,aes,ibex,jpeg}_placement_rc_matches_opensta` | `sta/analysis/tests.rs:334,415,492,512,542` | Re-pin `*_PLACEMENT` `Tol`s to measured residuals vs the `placement_rc` golden (OpenSTA on OpenROAD's placement estimate — divergence now intentional). jpeg's stays `#[ignore]`d (OpenSTA #582). Comments cite the calibration record, same as the `GCD_GUIDE` re-pin precedent. `AES_PLACEMENT`/`IBEX_PLACEMENT` currently alias SPEF tols — they become independently measured values. |
| `measure_{gcd,picorv32}_estimators_against_routed_truth` | `sta/analysis/tests.rs:2726,2826` | Compile unchanged (`_with_tree` signature kept). Print-only — new numbers become before/after evidence in the results shard. |
| `test_gcd_cts_ours_def_deterministic` + CTS golden consumers | `cts/mod.rs`, `tests/designs/gcd/gcd.cts.ours.*` | Audit: `measure_root` (`cts/tree.rs:441`) feeds calibrated caps into balance/repair decisions — DEF may change. If it does: regenerate `gcd.cts.ours.def`/`.report.json` via `tests/designs/generate_cts_ours.sh gcd` in the same commit; re-pin `cts_placement_rc` floors in cts STA comparisons as measured. If decisions don't move, nothing to do — record that in the shard. |
| `cts/mod.rs` ours-vs-ref comparisons (:1747,:2135 etc.) | `cts/mod.rs` | Structurally unaffected — both sides run the same calibrated estimator. Values move together; assertions are relative. |
| Power/irdrop goldens | `main.rs:2534,2703`; `tests/designs/*/power*`, `*.irdrop.*` | Audit: slew-dependent internal power may shift. Regenerate only what measurably moves, same commit, justified in shard. irdrop tests reportedly run without parasitics — verify before assuming. |
| `crates/grus-eda/src/tests.rs` CLI tests | — | Modes still run; no golden pins expected. Verify only. |

## New unit tests (`sta/parasitics.rs` `mod tests`)

Mirror the guide-model tests:

- `test_placement_wire_cap_scale` — synthetic two-pin fixture;
  `α` scales total wire cap exactly, `κ = 0` leaves coupling at 0.
- `test_placement_coupling_density` — two nets whose PD segments
  share a GCell pick up coupling; a lone net's leave-one-out
  `own` subtraction drives its coupling to ~0; a segment through a
  dense cell couples more than through a sparse one (shaping, not
  inflation).
- `test_placement_parasitics_deterministic` — two runs →
  bit-identical per-net totals (mirror
  `test_guide_parasitics_deterministic`).
- `placement_caps_match(design)` + `test_{gcd,picorv32}_placement_
  parasitics_match_model_caps` — mirror `guide_caps_match`
  (:2794): per-net `*D_NET` caps vs committed
  `<d>.placement.model.caps.txt` at 1e-6 relative, plus a
  routed-reality guard vs `<d>.rcx.spef` (aggregate total + median
  ratio bands set from the measurement, e.g. guide's [0.6,1.1] /
  [0.7,1.1] shape — final bounds recorded in the shard).

## New golden generator: `tests/designs/generate_placement_ours_spef.sh`

Host-side, mirrors `generate_guide_ours_spef.sh`:

1. `cargo build --release -p grus-eda`.
2. `grus-eda sta --lib … --tlef … --lef … --def <d>.placed.def
   --sdc <d>.sdc --parasitics placement --spef-out
   <d>.placement.ours.spef` (under `runs/` for picorv32; committed
   for gcd — check size < 1 MB before committing per AGENTS.md §2).
3. `python3 tests/designs/guide_caps.py extract
   <d>.placement.ours.spef <d>.placement.model.caps.txt` — reuses the
   existing extractor unedited (it is a generic `*D_NET` reader).

Committed: `tests/designs/gcd/gcd.placement.ours.spef` +
`gcd.placement.model.caps.txt`. Gitignored (picorv32 inputs already
are): `picorv32.placement.*` — regenerate after `generate_ref.sh`.

## Re-pin policy

- Any tolerance/ golden that moves gets re-pinned **in the same
  commit** as the behavior change, with the measured before/after in
  the commit message and results shard (AGENTS.md §7.5, guide
  precedent).
- Loosening a tolerance requires the root cause named — here the
  root cause is "calibrated model intentionally diverges from
  OpenROAD's placement estimate, fitted to routed extraction" —
  stated in the `Tol` doc comments.
- `expected_cap_mismatches` / `expected_nets` style pinned counts:
  re-measure before updating; they may only move for a named reason.

## Fail-proof breaks (AGENTS.md §7.7)

After green:

1. `coupling_kappa → 0` → `test_placement_coupling_density` and the
   routed-reality guard go red; restore.
2. `wire_cap_scale → 1.0` → `*_placement_parasitics_match_model_caps`
   goldens go red; restore.
3. Record both break/restore results in the shard.

## Verify lanes

- `cargo test --workspace --profile verify`
- clippy `-D warnings` (workflow.toml lane)
- `cargo test --release -p grus-eda-core sta` (sta-regression lane)
- Determinism: two `grus-eda sta --parasitics placement --spef-out`
  runs on gcd → identical sha256 (write_spef pins `*DATE`).
