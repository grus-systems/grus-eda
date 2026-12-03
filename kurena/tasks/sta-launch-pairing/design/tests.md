# sta-launch-pairing — tests & regression surface

## Must-pass gates (acceptance)

- `cargo test --workspace --profile verify` green.
- clippy `-D warnings` green.
- `sta_edge_latch_parasitic_{zero_wire,spef}_pinned` green against
  the regenerated pinned file.
- `assert_u_la3_d_max_arr` — the `sta-borrow-event-prop` named
  endpoint stays exact vs golden (2.1301377 ns).
- `golden_subset` gates stay green: endpoint pin-set equality +
  the named agreeing-endpoint subset within `GATE_TOL`. If a fix
  moves a subset endpoint *away* from golden beyond `GATE_TOL`,
  that's a regression, not progress.
- `borrow_cone_census*` tests: cone census, `EVENT_CAP`
  retention (capped vs `usize::MAX` identical scalar state and
  reports), cap-sensitivity named residuals — unchanged unless
  the fix legitimately alters the event set (then re-derive the
  census and record it).
- Determinism: `latch_parasitic` eval twice → identical report
  (existing determinism tests + manual double-run if the event
  set changed).

## Fixture regression sweep

The launch-pairing fix touches shared machinery — every fixture
with port seeds or latches is surface:

- **All `sta_edge/*` fixtures**: `latch_borrow` (8 latch cells,
  borrow paths), `latch_parasitic` (this task),
  `non_dlxtn_latch`, `clock_gate`/`propagated_clock` (ICG clock
  pins — parity walk through gating cells), `min_pulse_width`,
  `async_*`, `check_arcs`, `clock_uncertainty`,
  `hold_violation`, `resistor_loop`, `timing_derate`,
  `clock_uncertainty`, plus the shared `base.def` cases.
- **Design STA goldens**: `gcd`, `picorv32`, `aes`, `ibex`,
  `jpeg` — whichever `sta` comparison tests exist per fixture
  (strict or tolerance-gated per `docs/status.md`). These are
  single-clock buffered-tree designs: `c0 = 0` everywhere ⇒
  `par_min = 0b11` should be a *no-op* on them — any movement is
  a bug in the mask plumbing, not an accepted divergence.
- **Multi-clock fixtures** (`two_clock`, `t2_*` exception
  fixtures): the `pair_ok` multi-bit surface — `par_min = 0b11`
  requires both `g` bits to pair for defer; watch for new
  CrossDomain defers or changed slack.

Method: run the full suite, diff every endpoint field vs the
pre-fix baseline (not just pass/fail — the `*_pinned` tests only
compare to our own pinned file; the golden comparisons are the
real gate). Record moved fields in `results.md` with mechanism
attribution.

## Probe-stage tests (temporary, uncommitted)

- The §A.4 residual recount must reproduce 19/19 before any fix
  — sanity that the measurement method matches `PINNED.md`.
- After each fix commit, re-run the recount: the number must
  monotonically decrease (or stay with documented re-attribution).

## Proving the fix can fail (AGENTS.md §7.7)

For the parity fix specifically: temporarily revert
`par_min` to `0` on one site and confirm `u_lb3/D.min` regresses
to the `u_lb2` row — demonstrates the mask actually drives the
observed winner. Restore before commit.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (temporary probe +
  fix sites)
- `tests/designs/sta_edge/` (regression sweep — read-only)
- `kurena/tasks/sta-launch-pairing/design/`
