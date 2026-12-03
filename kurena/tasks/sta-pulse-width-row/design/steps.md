# sta-pulse-width-row — steps

Ordered, committable units. The change is small and fully determined;
ordering constraints are the version bump riding the first functional
commit and the re-pin following the code change.

## Step 0 — baseline

- `git status` clean on the task branch.
- Baseline green: `cargo test --workspace --profile verify` and
  `cargo clippy --workspace --all-targets -- -D warnings` (the
  `workflow.toml` verify pair). Record the current
  `latch_parasitic` pulse row count (22 both modes, per
  `reference.pinned.json`) — do not re-derive.

**Gate:** baseline green.

## Step 1 — sequential gate + version bump (one commit)

- `api.md` §1 edit in `build_graph`; §2 comment/doc updates; §3 test
  literal `MinPulseWidth` 3 -> 4 with comment fix.
- `Cargo.toml` `0.18.2` -> `0.18.3`; regenerate `Cargo.lock`
  (`cargo check` or `cargo build` does it).

**Gate:**

- `cargo test -p grus-eda-core --lib --profile verify latch_parasitic`
  — the `icg_latches_spef` census test passes with the new literal;
  the two `*_pinned` tests are expected to FAIL until Step 2 re-pins
  (ours=21 vs pinned=22) — that failure is the proof the row dropped.
- `cargo test -p grus-eda-core --lib --profile verify` for
  `check_arcs`, `min_pulse_width`, `async_arcs`, `clock_gate`,
  `skip_report`, `sta_edge` groups green.
- Spot-check `recognized_check_arcs["MinPulseWidth"] == 4` on
  `latch_parasitic` (the census test asserts it).

## Step 2 — re-pin + PINNED.md (one commit)

- `tests/designs/sta_edge/latch_parasitic/generate_pinned.sh`
  (release build + two `sta --json` runs + reshape; deterministic).
- Diff the pinned file: exactly the `u_icg/CLK` `(low)` row removed
  per mode; nothing else may move.
- `PINNED.md`: remove "`pulse_width` count 22 vs 21" from the
  residual-vs-golden list; update counts to the re-measured values
  (expected 19 -> 18 per mode — verify with the real comparator, do
  not assume; the 21 shared rows already matched at `Tol::STRICT`).
- Re-run `test_sta_edge_latch_parasitic_{zero_wire,spef}_pinned` —
  green against the regenerated file; `assert_u_la3_d_max_arr`
  unaffected.

**Gate:** pinned tests green; pinned diff is exactly -1 row per mode;
`cargo test --workspace --profile verify` + clippy green.

## Step 3 — docs (one commit)

- `docs/results.md`: dated entry per `docs.md` — before/after row
  counts (22 -> 21 both modes), `MinPulseWidth` 3 -> 4,
  `total_endpoints`/`arcs_skipped` deltas, the `clock_gate` caveat,
  the lib census, residual re-measurement, and exactly what ran.
- `docs/e3-sta.md` ~L288: deferred-check enumeration gains the
  non-sequential-cell clause.
- `docs/status.md`: prepend the `Last updated:`/`Previous:` chain
  entry; update the E3 row's `latch_parasitic` residual clause
  (pulse-row mismatch resolved; residual = launch-pairing family).

**Gate:** docs committed; full verify pair green.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock`
- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.reference.pinned.json`
- `tests/designs/sta_edge/latch_parasitic/PINNED.md`
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `kurena/tasks/sta-pulse-width-row/design/`
