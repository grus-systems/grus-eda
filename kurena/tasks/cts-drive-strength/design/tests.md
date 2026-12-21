# cts-drive-strength — Test plan

All new tests live in `crates/grus-eda-core/src/cts/mod.rs`
`#[cfg(test)] mod tests`, calling `pub(super)` items — the existing
harness (`load_design`, `sky130_hd`, `design_dir`, `require`) supplies
tech/lib/db; fixtures are the committed `gcd.*` plus the gitignored
`picorv32.*` (tests already `expect` those — fail loudly, never skip).

## Unit tests — severity helper

`group_wire_tau_ns` is pure (`&[(i32,i32,f32)]` + `WireRc` + dbu):

| Test | Asserts |
|---|---|
| `test_group_wire_tau_ns_exact` | hand-computed value on a tiny symmetric case (e.g. members at ±d around centroid, known caps): exact f32 equality or ≤1e-9 — pins the formula, not just its shape |
| `test_group_wire_tau_ns_degenerate` | single member at centroid → 0.0; `n == 0` → 0.0 (totality guard) |
| `test_group_wire_tau_ns_monotone` | tau strictly increases with branch length and with pin cap; tau scales linearly in `r_kohm_per_um` |

## Unit tests — `pick_buffer` (now `pub(super)`, returns `MacroId`)

Groups are `(PinId, (x,y))` — positions are explicit arguments, so
tests reuse **real sink pins from a loaded design** (for `cap_nom`)
with synthetic spread-out positions. Threshold-relative assertions
(`severity > 2 × WIRE_UPGRADE_TAU_NS`) keep the tests correct at
whatever value calibration lands.

| Test | Asserts |
|---|---|
| `test_pick_buffer_short_wire_cap_pick` | tight cluster, modest caps → returns the `MacroId` of the weakest `buf_list` member covering `c_est` (today: clkbuf_8) — unchanged behavior on short wires |
| `test_pick_buffer_long_wire_upgrades` | same pins spread so `group_wire_tau_ns > 2×WIRE_UPGRADE_TAU_NS` → returns `root_buf`'s `MacroId` (clkbuf_16 reachable interior — the acceptance criterion) |
| `test_pick_buffer_long_wire_cap_overflow` | long wire + `c_est` above `root_buf.max_cap` → strongest admitted fallback (`root_buf`), never a weaker non-covering pick |
| `test_pick_buffer_short_wire_cap_overflow` | tight cluster + `c_est` above every `buf_list` `max_cap` → `buf_list[0]` fallback — the pre-change fallback is preserved when the gate is closed |
| `test_pick_buffer_root_buf_dedup` | `root_buf` also present in `buf_list` → still returns a valid resolved `MacroId`, no double-eval panic |

`MacroId` equality is checked via `tech.macro_by_name` lookup of the
expected name — tests stay name-based like the rest of the suite.

## e2e / census

- `test_cts_census_picorv32`, `test_cts_tree_structure_gcd`,
  `test_cts_def_roundtrip_*`, `test_cts_propagated_sta_*` — must stay
  green unchanged (census ranges, not exact mixes). If picorv32's
  calibrated outcome upgrades a stable, meaningful count of buffers,
  add one explicit assertion on `tree_buffers` (e.g. interior
  clkbuf_16 present/absent per the recorded histogram) — only if the
  count is deterministic across runs, which it is by construction.
- `test_gcd_cts_ours_def_deterministic` — committed-vs-fresh golden;
  red iff gcd's tree changed → that is the regeneration signal
  (measurement.md §3).
- `cts_e2e` floors — re-measured; re-pin rules in measurement.md §3.
- `test_cts_untouched_def_identical` — non-clock DEF content
  byte-identical; must stay green (sizing touches only macro choice).

## Fail-proof record (AGENTS §7.7 — record in results entry)

After the change lands, break each new mechanism and confirm red:

- `WIRE_UPGRADE_TAU_NS = f32::INFINITY` (gate never opens) →
  `test_pick_buffer_long_wire_upgrades` red (returns clkbuf_8).
- `rc.r_kohm_per_um = 0.0` at the call site (or severity returns 0) →
  same test red — proves wire **R** is load-bearing, not just the
  threshold.
- Drop the `root_buf` prepend (admission without candidacy) → same
  test red.
- Restore; all green.

## Verify lanes

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`

Both must pass on the final diff (the kurena verify lanes).
