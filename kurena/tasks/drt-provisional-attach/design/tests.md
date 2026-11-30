# tests — pins, prove-it-red, regression surface (rev 2)

The rev-1 suite landed with `39e4065`: `test_attach_verdict`,
`test_try_pin_paint_clean_beats_provisional` (incl. the
inflated-clean prove-it-red), `test_try_pin_paint_proj_wins_score_tie`,
`test_try_pin_paint_provisional_gate`,
`test_try_pin_paint_tried_set_discipline`, and
`test_provisional_attach_records_collision` — all in `maze.rs`
`mod tests`. What remains: the dropped provisional-ordering pin,
stats assertions, and the reworded `tests/drt.rs` comment.

## 1. New unit pin — provisional-vs-provisional ordering

`test_try_pin_paint_provisional_k_foreign_ordering` (name
suggested; keep the `test_try_pin_paint_*` convention) — the pin
rev-1 `tests.md` specified inside `test_attach_candidate_ordering`
but the landed suite dropped. Two foreign-blocked candidates with
`k_foreign` 1 vs 2 → the `k_foreign = 1` candidate wins on score
(`(OCC_PENALTY + hist·HIST_STEP)·k` = `8·k` at `hist = 0`,
`ResHist::default()`).

**Fixture — no surgery needed**: `attach_fx(true)` already yields
one `Proj` candidate (vertical stub `x=1000, y∈[900,1000]` off
node0 into the pin rect) and one `Access` candidate (via plate at
`(2000,2000)` on both layers + degenerate upper stub — `node1`
sits at `(2000,2000)` so `by == av.y` paints no stub interval).
Block them asymmetrically:

- `Proj` → `k_foreign = 2`: two foreign nets across its stub
  window, e.g. `rasterize(0, RectDbu::new(950,700,1050,790),
  Occupant::Net(7))` (the window the existing tests use) plus a
  second `Net(8)` mark overlapping the same window.
- `Access` → `k_foreign = 1`: one `Net(7)` mark inside its via
  plate, e.g. `rasterize(1, RectDbu::new(1950,1950,2050,2050),
  Occupant::Net(7))` (the window
  `test_try_pin_paint_tried_set_discipline` (c) uses).

Expected: `fx_paint(.., hist=0, hard=false, Enabled,
ResHist::default(), ..)` returns `Some(AttachElem::Access(0))` —
score 8 beats 16 even though `Proj` wins class ties; this pins
that *score* (carrying `k_foreign`) orders the provisional class,
not enumeration order or class.

**Mark-window caveat**: the two candidates' scan windows are far
apart (x≈1000 stub vs x≈2000 plate) so the marks above do not
cross-contaminate; if a mark placement turns out to also clip the
other candidate, adjust the mark bbox inside each candidate's
exclusive window — the test run is the oracle. Keep `Net(7)` in
*both* blocks deliberately: `k_foreign` dedups per candidate, so
`Proj` sees `{7,8}` and `Access` sees `{7}`.

**Prove-it-red**: a sort key that drops `score` among provisionals
(e.g. `(foreign > 0, class, seq)`) picks `Proj` → test fails.
Record the flip in the commit message per E0 rule 7.

**Same-class variant (optional)**: if review wants the purest
form — two `Proj` candidates differing only in `k_foreign` — add a
second io rect to `db.pin_io_rects[0]` in the test (shapes are
`pin_io_rects` verbatim for io pins; both `(LayerId(0), rect)`
shapes pair with attach node 0 → candidates `Proj(0,0)`/`Proj(1,0)`)
and block each stub window with 2 vs 1 foreign nets. Only add this
if the Access-vs-Proj pin is judged insufficient — the score
formula makes `8·k` ordering class-independent anyway.

## 2. Stats assertions (`stats.md` §6)

- `test_provisional_attach_records_collision`: bind
  `let mut astats = AttachStats::default()`, pass `&mut astats`
  to `route_one_net`, assert after `Routed`:
  `prov_committed == 1`, `prov_painted == 1`, `prov_rejected == 0`,
  `foreign_pooled >= 1`.
- The `hard`/`Disabled` loop in the same test passes throwaway
  stats — optionally assert they stay all-zero there (the gate
  keeps foreign verdicts out of the pool; a nonzero counter under
  `hard`/`Disabled` would be a gate bug).
- The four other `route_one_net` test call sites (~L6094, ~L7258,
  ~L7932 loop) pass `&mut AttachStats::default()` — mechanical.

## 3. `tests/drt.rs` — comment reword only

`test_unrouted_probe_picorv32`'s doc comment currently claims
"the foreign-only-blocked attach candidate set is empty on this
design". Replace with the precise claim (fill in measured census
numbers after step 2 of `steps.md`):

> `drt-provisional-attach` measured the identical decomposition
> before/after (route digest unchanged — **no provisional attach
> committed** on this design; the `GRUS_DRT_TIMING` attach census
> reports `foreign_pooled=… prov_painted=… prov_rejected=…
> prov_committed=0` — whether foreign-only candidates were pooled
> at all is exactly what those counters measure,
> `docs/results.md`).

All literals (`2137`/`3489`, class counts, union census `136`)
stay — the route is byte-identical so nothing re-pins.

## 4. Regression surface — verify, don't re-derive

Landed-and-green, must stay green unchanged (the diff is
observational):

- `GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST` (`OccMode::Disabled`
  byte-identity), `test_rayon_route_determinism`,
  `test_maze_determinism`, e2e DEF determinism,
  `test_res_hist_step_divergence`, `test_maze_occupancy`.
- `test_unrouted_probe_gcd` literals, `test_maze_census` counts —
  unchanged (route identical).
- Goldens: `generate_drt_ours.sh gcd` + `check_drt_ours.sh gcd`
  must produce an empty `git diff` — run once as proof, not
  because movement is expected.
- picorv32 ignored-leg literals: unchanged; the leg is not
  re-run for literals (see `steps.md` step 2 — only the census
  leg re-runs, for the attach counters).

## 5. Prove-it-red checklist (this revision)

- Ordering pin: sort key `(foreign > 0, class, seq)` (score
  dropped) must fail
  `test_try_pin_paint_provisional_k_foreign_ordering`.
- Stats honesty: temporarily count `prov_committed` before the
  `stub_blocked` early return → a fixture with a provisional pin
  on a stub-blocked net would over-count; the Routed-path-only
  placement is the pin (`stats.md` §8). No dedicated red test —
  code-review-level invariant, noted in commit message.
- Gate regression is already pinned by
  `test_try_pin_paint_provisional_gate`; the stats variant
  (all-zero counters under `hard`/`Disabled`) is asserted in §2
  if cheap.
