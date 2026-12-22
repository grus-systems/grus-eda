# placement-rc-recalibrate — test plan

The constant change moves cap *values* only — topology, resistors,
pin-attach, and the estimator structure cannot move. Two classes of
work: (a) regenerate the goldens that pin exact cap values, (b)
re-measure and re-pin every tolerance/def artifact whose residuals
shift, all in the flip commit.

## Affected-test inventory

| Test | File | Disposition |
|---|---|---|
| `test_{gcd,picorv32}_placement_parasitics_match_model_caps` | `sta/parasitics.rs:3726,3731` | **Regenerate goldens.** Per-net caps vs `<d>.placement.model.caps.txt` at 1e-6 relative go red by design; regenerate via `tests/designs/generate_placement_ours_spef.sh <d>` (release binary, post-flip). The routed-reality guard vs `<d>.rcx.spef` (total ∈ [0.8,1.3], median ∈ [0.8,1.25]) should stay green — the score-optimal point keeps aggregate ratios near 1; a breach means the winner is wrong, not the band. Update the "Measured 2026-12-23" comment with new ratios. |
| `test_{gcd,picorv32,aes,ibex,jpeg}_placement_rc_matches_opensta` | `sta/analysis/tests.rs:358,439,517,541,572` | **Re-measure, re-pin if moved.** Our placement-RC STA vs the committed `placement_rc` OpenSTA goldens shifts with cap values. Run each, record new max \|arr\|/\|slack\|/slew/TNS residuals; re-pin `*_PLACEMENT` `Tol`s only where a floor is exceeded, with measured values + shard pointer in the doc comments (same pattern as the 2026-12-23 re-pin). jpeg stays `#[ignore]`d (OpenSTA #582). |
| `test_placement_vs_spef_sta_agree` | `sta/analysis/tests.rs` | **Unchanged** — runs `estimate_placement_parasitics_kind` under `NEUTRAL`; bit-exact by construction. |
| `test_pd_vs_spef_parasitics_agree`, `test_pd_edge_multiset_vs_placement_spef`, `test_pd_length_vs_placement_spef` | `sta/parasitics.rs` (~2087, 2208) | **Unchanged** — NEUTRAL / topology arms; the guardrail evidence that tree≡SPEF survives. |
| `test_placement_wire_cap_scale`, `test_placement_coupling_density`, `test_placement_parasitics_deterministic` | `sta/parasitics.rs:3421,3470,3577` | **Unchanged** — relational (scale factor, density shaping, run-to-run determinism); `CALIBRATED` is only a base value. |
| `test_{gcd,picorv32}_cts_e2e` | `cts/mod.rs:1435,1440` | **Measure.** `measure_root` (`cts/tree.rs:463`) feeds calibrated caps into balance/repair trials — delays shift, so DEF *and* STA residuals vs the TritonCTS `cts_placement_rc` golden shift. If `run_cts` output moves: regenerate `gcd.cts.ours.def`/`.report.json` via `tests/designs/generate_cts_ours.sh gcd` (picorv32's are gitignored) in the same commit and re-pin `CtsTol` floors / `*_CTS_SKEW_ABS_NS` / `CLK_PIN_SANITY_*` to measured values. If nothing moves, record that in the shard (the placement-rc-model precedent). |
| `test_{gcd,picorv32}_cts_ours_def_deterministic`, `test_{gcd,picorv32}_cts_decomposition`, `test_cts_skew_decomposition_*` | `cts/mod.rs` | Same disposition as above — they consume the same `run_cts`/parasitics surface; reds classify per the e2e row. |
| `placement_tree_probe_dump` / `placement_tree_probe_emit` | `sta/analysis/tests.rs:8278,8468` | `#[ignore]`d — not verify gates. `dump` output is constant-independent; `emit` post-flip would write `pd-shipped` at the *new* constants (harmless; evidence already captured pre-flip). |
| Power / irdrop paths | `main.rs:2534,2703` | **Audit only.** placement-rc-model verified no committed golden exercises `--parasitics "placement RC"` on these paths; re-confirm (`rg` the test callers) — expected zero diffs. |
| `crates/grus-eda/src/tests.rs` CLI tests | — | Modes still run; verify only, no golden pins expected. |
| NEUTRAL-equivalence suite | various | Bit-exact unchanged — this is the acceptance's explicit guardrail; any red here is a real bug, not a re-pin. |

## Golden regeneration (flip commit, same commit as constants)

```
cargo build --release -p grus-eda
tests/designs/generate_placement_ours_spef.sh gcd
tests/designs/generate_placement_ours_spef.sh picorv32
# only if CTS moved:
tests/designs/generate_cts_ours.sh gcd
```

Committed outputs: `gcd.placement.ours.spef` (~110 KB),
`gcd.placement.model.caps.txt`,
`picorv32.placement.model.caps.txt` (picorv32's SPEF stays
gitignored, same split as before). `write_spef` pins `*DATE` —
reruns are byte-deterministic.

## Re-pin policy

- Every moved tolerance/golden re-pins **in the flip commit** with
  the measured before/after in the commit message and the shard
  (AGENTS.md §7.5).
- Loosening requires the root cause named — here it is "cap values
  intentionally track routed extraction at the refined optimum;
  divergence from OpenROAD's placement estimate is by design" —
  stated in the `Tol`/`CtsTol` doc comments.
- Pinned counts (`expected_cap_mismatches`, join anchors, endpoint
  counts) may only move for a named reason — none are expected to.

## Fail-proof breaks (AGENTS.md §7.7)

After green, on the flipped tree:

1. `coupling_kappa → 0` (or `wire_cap_scale → 1.0`) →
   `test_{gcd,picorv32}_placement_parasitics_match_model_caps`
   goldens go red → restore.
2. Record break/restore results in the shard entry.

## Byte-determinism

- `test_placement_parasitics_deterministic` stays green (sequential
  density accumulation, query-only `own` map — unchanged code).
- Two `grus-eda sta --parasitics placement --spef-out` runs on
  `gcd.placed.def` post-flip → identical sha256; the emitted SPEF
  equals the committed `gcd.placement.ours.spef` modulo `*VERSION`
  (same check the tree-accuracy ticket ran).
- `git status` under `tests/designs/` shows only the intended
  golden diffs — no census/probe-harness drift.

## Verify lanes

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --release -p grus-eda-core sta` (sta-regression lane —
  heavy; selected because the spec has no `## Verify` section, so
  all configured lanes run. Needs the release build + PDK; the
  `*_matches_opensta` comparisons read committed
  `*.sta.reference.json` goldens).
