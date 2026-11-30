# n7-power-gap — Docs

## `docs/results.md` — two dated entries

**Entry 1 (step 1, BEFORE fixes)** — required by acceptance:

- Group-split table: ours vs OpenSTA `power_groups` for gcd + picorv32
  (Sequential/Combinational/Clock × int/sw/leak/total + totals).
- Origin-count comparison: ours `unknown=232`/`6602` vs OpenSTA's
  per-pin `propagated` coverage (gcd pin probe: every sampled pin
  `propagated`, incl. comb and flop D/Q).
- `inst_feed_total_w` before-deltas: gcd `2.849576e-4` vs `1.036152e-3`
  (−72.5 %), picorv32 `8.127580e-3` vs `1.439582e-2` (−43.5 %).
- Attribution: the gap is carried by the unknown-net-semantics residual
  — single-pass Kahn leaves sequential-feedback cones `Unknown {0,0}`;
  the mbs probe transcript (grounded loop resolves, toggle stays
  unknown, `f_clk` clip) is quoted as the mechanism evidence.
- The `mbs`/`mbs2` OpenSTA probe numbers (per-pin table, both periods)
  — measured this planning pass, reproduced by the committed
  `generate_seqcone_ref.sh` in step 2.

**Entry 2 (step 4, AFTER)**:

- Same table post-fix; `inst_feed_total_w` after-deltas; per-group
  residual attribution with measured contributions (what's left and
  which named residual carries it).
- E8 `irdrop.rs` gate before/after: worst-drop/per-pin deltas per net,
  estimator/mesh/total axes from `test_irdrop_reference_power_axis`.
- `estimate_power` runtime on gcd/picorv32 before/after (iteration
  cost), contended-vs-clean noted.
- `PICORV32_VGND_PIN_FLOOR_V` disposition.
- VCD-annotated gcd `report_power` re-measurement (annotated cones now
  resolve — the ~2 % claim is re-verified or corrected).

## `docs/status.md`

- **N7 row**: residuals rewritten — unknown-net semantics narrowed to
  the measured remainders (multi-clock clip, latch/QN clip semantics,
  `P≠0.5` clipped formula, ungrounded-converged edge cases); the
  cyclic-propagation item marked done with the fixture name.
- **E8 row**: worst-drop/per-pin numbers and `inst_feed_total_w` deltas
  refreshed; floor constant's justification updated if tightened.

## `docs/roadmap.md`

- N7 status paragraph: AP3's "resolution iterates to a fixed point"
  corrected — the code was single-pass Kahn until this ticket; describe
  the two-phase (Kahn + cyclic fixed-point) reality and the `f_clk`
  sequential clip as the measured rule.
- Item 3 (N7 power / E8 IR drop): progress note with the measured
  before/after `inst_feed_total_w` deltas; remaining residuals named.

## `tests/designs/README.md`

- `mbs` fixture entry: purpose (grounded sequential loops vs autonomous
  cones), generator script, golden file.

## Commit hygiene

- Reference/golden files only via the committed scripts, rerun before
  commit (`git diff` clean — E0 rule 1).
- Version bump `0.17.1 → 0.17.2` inside the step-3 functional commit.
- No commits of probe scratch (`tmp/n7probe/`, `runs/irdrop/*` are
  gitignored or removed).
