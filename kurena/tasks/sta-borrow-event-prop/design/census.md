# sta-borrow-event-prop — borrow-cone census

The spec requires the census **before** the consumer restructure lands:
count distinct arrival events per `(pin, polarity)` on the borrow cone
for `latch_parasitic` (zero-wire and SPEF) and size the cone on
`latchscale`, then record the table in `docs/results.md` and justify
`EVENT_CAP` from the data. This document fixes what is measured, how,
and the decision rule.

## Instrument

Event propagation (`steps.md` step 2) is itself the census
instrument — there is no cheaper faithful counter, because "distinct
arrival events" is defined by the propagation semantics (origin-keyed,
per-corner extremes). To census *before* consumers land, `eval_sta`
gains an `event_cap: usize` parameter; production callers pass
`EVENT_CAP`, the census tests pass `usize::MAX` (uncapped). The census
commit is scalar-invariant, so running uncapped changes no output.

`borrow_cone` membership and `ArrivalEvent` production are already in
place at this point; the census only reads `EvalOutcome.events` plus
`StaPrepared.borrow_cone`.

## Measurements

For each fixture run, emit one table (via `println!`, harvested with
`cargo test -- --nocapture`; the tests themselves assert only
structural sanity and always run — no silent skips):

1. **`latch_parasitic` zero-wire** (`tests/designs/sta_edge/
   latch_parasitic/`, `parasitics=None`) and **SPEF** (committed
   `.spef`), through `prepare_sta` + `eval_sta` with
   `event_cap = usize::MAX`.
2. **`latchscale` s1** (`tests/designs/latchscale/s1.placed.def` +
   committed Liberty/SDC per `measure.sh`), uncapped — this bounds the
   cone-size question the prior task left open (acyclic by
   construction, W×D latch array).
3. **`latch_borrow`** (`tests/designs/sta_edge/latch_borrow/`,
   `latch_borrow.def` + `latch.sdc` — the same wiring
   `slew_parity_fixture`/`assert_sta_edge_reference` use) — **R1
   addition**: a second borrow-cone fixture for the `min_only`
   evidence; cheap and already wired for `prepare_sta` + `eval_sta`.

Per `(pin, pol)` on cone pins, record:

- `n_events` — post-merge, uncapped count.
- `n_origins` — distinct `origin` values (≤ `n_events`; diverges only
  if same-origin events survive at different `(pin,pol)`… they cannot —
  `merge_event` keys on `(origin,pol)` — so `n_origins == n_events`;
  keep the column as a sanity check).
- Distribution: max / mean / p50 / p99 of `n_events`, plus a histogram
  over buckets `[1, 2, 4, 8, 16, 32, 64, >64]`.
- Split by pin class: latch-`D` check pins (`graph.checks` entries
  with `check.latch`), `borrow-Q` pins (`latch_borrow` **destination**
  pins — where per-launch fan-in materializes), all other cone pins.
  **R1 correction:** the landed code classified on
  `latch_borrow.keys().map(|&(_, q)| q)` labeled "borrow-src" — that
  yields the Q (dst) pin, and latch-D check pins already cover every
  D pin, so the printed class was mislabeled *and* redundant. Drop
  the D-source class; keep `borrow-Q`. Print `borrow_d`/`latch_d`
  counts as a sanity line (`borrow_d ⊆ latch_d` expected — every
  `latch_borrow` key's first element is a latch-D check pin).
- **`min_only` event count** (R1 evidence for `mechanism.md`'s
  net-stage fix): events with `arrival_max == f32::NEG_INFINITY &&
  arrival_min < f32::INFINITY`, total and per class — nonzero means
  the hoisted net-stage shift is exercised on that fixture.
- **Cap demand**: for caps `{4, 8, 16, 32}` count `(pin,pol)` slots
  exceeding each — the direct input to `EVENT_CAP`. (R1: the
  `merge_event` replay below now enforces `cap` as a hard bound, so
  cap=4 demand is reported honestly.)
- **Pruning impact at candidate caps**: for `cap ∈ {8, 16}` report how
  many events would be dropped and whether any dropped event holds a
  per-field extreme (`arrival`/`dly`/`slew` × `max`/`min`) — it cannot,
  retention is unconditional, so this column verifies the keep-set
  actually fired.

Also record, per fixture: `borrow_cone` pin count vs `num_pins`,
`eval_sta` wall time uncapped vs `EVENT_CAP` (informational —
`std::time::Instant` around the call; the verify-profile gate is the
real number), and total events allocated. **R1:** the landed census
times only the uncapped run — add a second timed `eval_sta` at
`EVENT_CAP` and print both `eval_ms` figures so `results.md` can
record uncapped-vs-capped wall time per fixture.

If uncapped `latchscale` s1 event counts explode beyond a few hundred
per `(pin,pol)` (cone fan-in compounds per stage), cap the census at a
sanity bound (e.g. 4096 per slot, counted via a temporary assertion or
a `event_cap = 4096` run plus an overflow counter), record the
truncation honestly in `results.md`, and let the `EVENT_CAP` decision
rest on `latch_parasitic` — `latchscale` then measures the *cost* of
the cap, not the demand.

## EVENT_CAP decision rule

`EVENT_CAP` starts at 8 (prior `api.md`). The census may move it:

- `cap = max(8, next_pow2(max n_events over latch_parasitic
  (pin,pol) slots, both modes))` — i.e., the cap must cover the
  largest observed launch fan-in on the fixture the fix targets.
- If `latch_parasitic` max ≤ 8, keep 8 and record "no pruning on
  target fixture".
- Cross-check `latchscale`: if the chosen cap prunes a non-trivial
  fraction of `(pin,pol)` slots (> ~5%), record the fraction; a large
  pruned fraction is not automatically a blocker (extremes are
  retained) but must be named in `results.md` with the accuracy
  statement from `tests.md` step "cap sensitivity".
- The constant lives next to `PinTimingState` usage in `analysis.rs`
  with a comment citing the census date and the observed max.

## Where it lands

- `docs/results.md`: dated entry — fixture, mode, cone pins, event
  distribution table, cap-demand counts, chosen `EVENT_CAP` +
  justification, uncapped-vs-capped eval wall time.
  **R1:** paste the *complete* printed census output (max/mean/p50/
  p99, histogram, class split, cap-demand `{4,8,16,32}`, prune
  impact, `eval_ms` uncapped vs capped) — the v0.17.5 entry recorded
  only max/total and review rejected the condensation. Re-run after
  the R1 class-split + `min_only` counter changes; the table
  supersedes the condensed one.
- `docs/e3-sta.md` / `docs/status.md`: one-line pointer to the census
  result in the borrow/latch paragraph (`docs.md`).
- The census tests themselves stay in `analysis.rs` `#[cfg(test)]` —
  they re-run on every `cargo test` and fail loudly if the fixture
  files are missing (PDK/liberty resolution identical to the existing
  `sta_edge` tests).

## Escalation

- Uncapped event counts on `latch_parasitic` exceed ~64 per `(pin,pol)`
  → the side table may be the wrong shape; stop and re-plan rather
  than raising the cap blindly.
- `latchscale` uncapped is intractable (> ~10⁶ total events or
  minutes-scale eval) → record the bound, use `event_cap = 4096`
  census, proceed; the cap's accuracy on `latchscale` is then measured
  by the cap-sensitivity comparison in `tests.md`, not assumed.
- Census contradicts `probe_borrow.txt`'s 4–8 paths/endpoint (e.g.
  events ≪ paths) → propagation is dropping origins somewhere; debug
  before consumers land, since every downstream number depends on it.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (census tests + `event_cap`
  parameter)
- `docs/results.md` (census table + `EVENT_CAP` justification)
- `docs/e3-sta.md`, `docs/status.md` (pointer lines)
- `tests/designs/sta_edge/latch_parasitic/` (read-only fixtures +
  SPEF)
- `tests/designs/latchscale/` (read-only `s1.placed.def` + `measure.sh`
  inputs)
- `kurena/tasks/sta-borrow-event-prop/design/`
