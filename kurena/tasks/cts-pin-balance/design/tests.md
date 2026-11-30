# cts-pin-balance — Test plan

All new tests live in `crates/grus-eda-core/src/cts/` (`#[cfg(test)]`
in commit 1). They reuse the existing harness pieces in
`cts/mod.rs` tests: `cts_sta_run`, `clock_pin_latencies`,
`collect_diffs`, golden readers for `*.cts.reference.json` /
`*.cts.sta.reference.json`. Fixtures: `gcd.*` committed;
`picorv32.*` gitignored but regenerable — tests must **fail loudly**
if absent (no silent skip; same rule as existing picorv32 tests,
which already `expect` the files).

## Instrument validation (must pass before attribution is trusted)

| Test | Asserts |
|---|---|
| `test_cts_delay_breakdown_matches_sta_gcd` | per-sink `|replay.arrival − arrival_max[RISE]| ≤ ε` on our gcd tree; prints max diff |
| `test_cts_delay_breakdown_matches_sta_picorv32` | same on our picorv32 tree (1,597 sinks) |
| `test_cts_delay_breakdown_matches_sta_reference_gcd` | same on `gcd.cts.def` (committed) — proves the instrument on *reference* buffers/dummies |
| `test_cts_delay_breakdown_matches_sta_reference_picorv32` | same on `picorv32.cts.def` (regenerable) |

ε starts at `1e-5 ns`; record the actual max per tree in results.md
(expect ~1e-6 — arithmetic is identical). A failure means the
replica drifted (`RD_SCALE`, slew path, `sink_cap` edge case) — fix
the instrument, never loosen ε to fit.

Also asserted inside the breakdown tests:

- `arrival == seed + wire + cell` per pin (decomposition is exact,
  not approximate).
- Dummy census count on ref trees equals the hand-checkable
  `outfan ≤ 1` count and is printed next to the
  `dummy_loads` total from `*.cts.reference.json`.
- Ours↔ref sink-name join for hybrid spreads is total (every sink
  name resolves both ways).

## Decomposition output (acceptance item 1)

`test_cts_skew_decomposition_picorv32` prints — and results.md pastes
verbatim — the table from `diagnosis.md`: `A B C D S_r`, both
orderings, interaction, `D − S_r`, per-pin `ΔW`/`ΔC` stats, the
extreme-pin table with dummy flags. gcd gets the same table (small,
but proves the instrument isn't picorv32-tuned).

## Balancing tests (commit 2)

- `test_cts_balance_picorv32_skew_within_bound` — the e2e gate:
  ours spread vs `max(25 ps, 25%)·36.209 ps` — **or** the named
  residual path: if outside, assert the recorded floor constant
  holds and results.md names the cause. Never widen.
- `test_cts_balance_gcd_no_regression` — gcd spread stays ≤ its
  bound vs 1.372 ps reference (currently 2.150 ps); the adopt-check
  should make this structural.
- `test_cts_balance_determinism` — run `run_cts` twice on the same
  input, DEF bytes identical (existing emit-twice pattern extended
  to post-balance state).
- `test_cts_dummy_loads_census` — if dummy insert was implemented:
  `report.dummy_loads` non-empty, every entry's cell has no
  net-driving output, DEF re-parse reproduces the same census.
- Buffer census + `avg_sink_wirelength_um` HPWL proxy printed in the
  e2e test output and recorded in results.md (acceptance item 3).

## Fail-proof record (AGENTS §7.7)

After the fix lands, deliberately break each new mechanism and
confirm the matching test goes red, then restore:

- breakdown: perturb `RD_SCALE` replica → validation tests red.
- dummy what-if: apply `cap_scale = 0` to tree-buffer pins →
  `D − S_r` changes → decomposition test output differs (record the
  delta in results.md).
- balance pass: disable the indicted operator → e2e skew test red
  (or residual floor re-asserted) → proves the operator is what
  moved the number.
- adopt-check: force `best = trial` unconditionally → gcd DEF diff
  appears (or doesn't — record which; if gcd genuinely can't
  improve, the check is belt-and-suspenders and say so).

## Existing-suite impact

- `cargo test --workspace --profile verify` and
  `cargo clippy --workspace --all-targets -- -D warnings` must pass —
  the kurena verify commands.
- `test_cts_untouched_def_identical` (non-clock DEF byte-identical)
  must stay green — balancing touches only clock nets/cells.
- If dummy cells are named `clkbuf_*` and use pin `A`, the T2
  assertions about clknet membership still hold; if any assertion
  breaks, that's a signal the dummy shape is wrong — fix the dummy,
  not the assertion.
