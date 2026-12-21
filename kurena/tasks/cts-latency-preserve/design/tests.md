# cts-latency-preserve — Test plan

The experiment phase needs no new tests — it measures. Tests matter
only on **Branch P** (a production change ships) and even there the
shape depends on which rule won (`decision.md`). Branch N adds none.

## Branch N — negative result

No new tests, no modified tests. The existing suite must stay green
trivially (no code changed); run the verify lanes anyway as the
recorded gate.

## Branch P — Shape T (threshold retune only)

- `pick_buffer`/`group_wire_tau_ns` unit tests pass explicit
  `upgrade_tau_ns` values — const changes cannot break them; confirm
  green, no edits.
- `test_{gcd,picorv32}_cts_e2e` / `cts_decomposition` — re-measure;
  re-pin `CtsTol`/`PICORV32_CTS_SKEW_ABS_NS` floors only where values
  improve or hold, never loosen; each moved const's comment cites the
  results entry (named-residual protocol, same as cts-drive-strength).
- `test_gcd_cts_ours_def_deterministic` — red iff gcd's tree changed →
  that red IS the golden-regeneration signal; regenerate via
  `generate_cts_ours.sh gcd`, keep the diff only with the before/after
  justification, update `tests/designs/README.md` counts.
- `test_cts_census_picorv32`, `test_cts_tree_structure_gcd`,
  `test_cts_untouched_def_identical`, `test_cts_propagated_sta_*` —
  must stay green unchanged (census ranges and byte-identity
  boundaries are not exact-mix assertions).

## Branch P — Shape W (wirelength-gated leaf severity)

All Shape-T items **plus**, in `cts/mod.rs` `#[cfg(test)] mod tests`
(calling `pub(super)` items — the existing harness supplies
tech/lib/db; fixtures are committed `gcd.*` + gitignored
`picorv32.*`, which tests already `expect` — fail loudly, never skip):

| Test | Asserts |
|---|---|
| `<helper>_exact` | hand-computed value on a tiny symmetric case (members at known offsets, known dbu) — pins the formula, mirroring `test_group_wire_tau_ns_exact` |
| `<helper>_degenerate` | single member at centroid → 0.0; `n == 0` → 0.0 |
| `<helper>_monotone` | statistic strictly increases with branch length; invariant to member cap (it is a geometry measure, not a tau) |
| `test_pick_buffer_leaf_gate_span` | leaf gate open (spread members beyond the µm threshold) → `root_buf`'s `MacroId`; same group under the tau gate → `buf_list` pick — proves the two severities dispatch independently |
| `test_pick_buffer_leaf_gate_closed` | tight cluster under both gates → `clkbuf_8` cap pick — unchanged short-wire behavior |
| `test_pick_buffer_gate_fallback` | gate open + `c_est` above every admitted `max_cap` → strongest admitted fallback, on both gate kinds |

If the winning statistic is the bbox half-perimeter (no new helper),
the helper rows drop and the `pick_buffer` rows cover the gate dispatch
only.

## Fail-proof record (AGENTS §7.7 — record in results entry)

After the change lands, break each new mechanism and confirm red, then
restore:

- Shape T: set the adopted threshold to `f32::INFINITY` (gate never
  opens) → the e2e picorv32 latency fields move back toward the
  pre-change values — proves the e2e gate actually guards the new
  decision (the cts-drive-strength precedent: leaf pinned to trunk
  threshold turned `test_picorv32_cts_e2e` red).
- Shape W: helper → 0.0 or threshold → `f32::INFINITY` →
  `pick_buffer` leaf-gate tests red; `rc.r_kohm_per_um`-style check
  does not apply (geometry gate has no R term — instead break the
  statistic's distance term and confirm the same tests red).
- Restore; all green.

## Verify lanes (both branches)

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`

Both must pass on the final diff.
