# n7-residual-sweep: census every named N7 residual, fix what is bounded

The N7 arc closed its headline residual (`inst_feed_total_w`
+17.4 % → −0.11 %, v0.18.18) but left a set of smaller named
residuals across `docs/roadmap.md` (N7 section), `docs/status.md`
(N7 row), and `docs/results.md` (2026-12-08 `n7-cyclic-iterate`
entry). This ticket sweeps them: **measure each residual's
current magnitude against its tolerance/golden first, then ship
at most one bounded fix for whatever proves actionable.**

## The residual inventory (pre-registered scope)

1. **Per-pin cap misses at `CYCLIC_MAX_SWEEPS = 96`** —
   `_05254_/Y` 4.06×, `_05257_/Y` 8.20×, `_08961_/X` 0.218×
   (fast risers + late bloomer a single global cap cannot fit),
   plus the `prob_one`-side misses (`_08961_` ΔP −0.98,
   `_09581_` −0.43) and the converged zero-trickle row
   `_04922_/Y`. Standing discriminator: the committed
   `kurena/tasks/n7-cyclic-iterate/design/trajectory.tsv` +
   `classification.md` and `picorv32.activity.reference.json`.
   Candidate mechanism to *evaluate* (not assume): a per-net or
   per-SCC adaptive sweep cap — but only if the trajectory data
   supports it (e.g. the misses' k* are genuinely different, not
   noise).
2. **zero-wire-parasitics switching term** — the residual named
   in the N7 roadmap row (VCD/SAIF-path switching power on
   zero-parasitic nets; gcd fixture context).
3. **state-weighted `when` leakage attribution** — named in the
   same roadmap row.
4. **per-pin/per-net annotation gap** (`s_full` `y` divergence).
5. **`unknown`-net `prob_one: Some(0.0)` / `when`-literal
   semantics** — OpenSTA's own `when` weight on `unknown` nets
   unmeasured.
6. **Unmeasured precedence choices** — `user`-vs-dump,
   `-pins`-vs-`-input_ports`, duplicate `-pins` last-wins.
7. **OpenSTA `user`-under-`input N` accounting** — OpenSTA counts
   `user` activity under its `input N` split where we report
   `user N` per net.

## Phase A — magnitude census (required first)

For each inventory item, measure its *current* magnitude on the
committed goldens/fixtures and record it in the design doc:

- items 1: re-derive the 3 misses + ΔP misses + trickle row from
  the committed trajectory/golden data (no new legs needed unless
  a specific question requires one);
- items 2–3: run the relevant `power` goldens (`mb`/`mbw`/`mba`/
  `mbs`, gcd SAID/VCD paths as applicable) and quantify the
  residual vs the documented tolerance;
- items 4–7: measurement legs on the smallest fixture that
  exercises each semantics (microbench preferred; OpenROAD probe
  inside librelane where a golden is needed — same boundary as
  `pico_act_probe*`);
- every leg `cmp`-clean across two processes; gcd/picorv32
  controls checked where a change could plausibly ship.

Output: a per-item table — magnitude, tolerance, fixture,
verdict candidate (`bounded-fixable` / `named-residual-sharpen` /
`out-of-scope`).

## Phase B — at most one bounded fix

Only for the single best `bounded-fixable` item, and only if it
clears: real magnitude vs tolerance, a named mechanism, no
regression on gcd/picorv32 controls, E8 `irdrop.rs` gate green,
golden re-pins with prove-red, determinism `cmp`-clean, version
bump per repo rules.

If nothing clears the bar: measurement-only landing — the census
table + sharpened residual text in `docs/status.md`/`docs/roadmap.md`,
no `crates/` change, no version bump.

## Hard constraints

- OpenSTA is GPL — tool outputs and published descriptions only.
- Phase-A instrumentation ephemeral unless Phase B ships.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green.
- Version bump iff shipped output changes (same commit).

## Files

- `crates/grus-eda-core/src/activity.rs`, `power.rs` (Phase B
  only)
- `crates/grus-eda-core/tests/` (goldens if Phase B lands)
- `tests/designs/` (new probe/golden only if an item needs one)
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md`
- `kurena/tasks/n7-residual-sweep/design/` — census table +
  per-item verdicts
