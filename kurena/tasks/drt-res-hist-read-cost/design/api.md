# api — signatures and plumbing (target state)

> **Status @ `fd108d0`:** §1–2 (ResStats/PhaseStats + emission)
> and the R1 (`NetRun.cost_cache`) + R2b (`cells_nonzero`,
> `BTreeMap` store) deltas are **implemented and committed** —
> this file is now the record of what landed, not a plan. The
> profile picked R2b+R1 (`resume.md` §1); R2a/R3a were not taken.

Everything lives in `crates/grus-eda-core/src/drt/maze.rs` except
emission context in `main.rs` (unchanged — counters print to stderr
from `route_prepared`, not the census JSON). Line numbers are
`maze.rs` @ `9319326`; names are stable, lines move. Sections mark
which option each delta belongs to (all committed @ `fd108d0`).

## 1. `ResStats` census — instrumentation commit (always lands)

```rust
/// Per-query res-hist census — the `ScanStats` pattern applied to
/// the res-hist read/write volume. Unconditional slot-local adds;
/// only emission is `GRUS_DRT_TIMING`-gated. Lives inside `ResHist`
/// so every hot site (`edge_cost`, `extend_once`, `try_pin_paint`,
/// `record_hits` via `ResCtx.hist`, `route_prepared`) counts
/// through the `&ResHist` it already holds — zero signature churn.
struct ResStats { slots: [ResStatsSlot; STAT_SLOTS] }

#[repr(align(64))]
#[derive(Default)]
struct ResStatsSlot { /* one AtomicU64 per counter, profile.md §1 */ }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResTotals { /* plain u64 mirror of the counters */ }
```

- Reuses the existing `STAT_SLOTS`/`STAT_TICKET`/`STAT_SLOT`
  machinery — same TLS ticket indexes both censuses; slots are
  per-census arrays so no cross-talk.
- `ResHist` gains `stats: ResStats`; `ResHist::new` initializes it
  (`stats: ResStats::default()`); `#[derive(Default)]` on `ResHist`
  keeps working via `impl Default for ResStats`
  (`std::array::from_fn`, the `ScanStats` impl verbatim).
- `ResHist::stats` field is private; readers go through
  `res_hist.stats.totals()` — `route_prepared` owns `res_hist`
  mutably so it reads directly; no accessor needed elsewhere
  (counters only ever *write* through `&ResHist`).
- `ResStats::bump(&self, f: impl Fn(&ResStatsSlot) -> &AtomicU64,
  n: u64)` mirrors `ScanStats::slot()`/`get()`; bulk adds
  (`keys` deltas) pass `n > 1`.
- `cells()` site attribution: add a `site: CellSite` param
  (`#[derive(Clone, Copy)] enum CellSite { Edge, Attach, Write }`)
  OR bump per-site counters at the three call-site groups —
  `cells_sorted` is the only write-path caller of `cells()`.
  Pick the smaller diff; `cells()` is `pub(crate)`-internal
  (`fn`, not `pub(crate) fn` — verify at implementation; either
  way only maze.rs callers exist).
- Counters increment unconditionally where cheap (`pops`,
  `ecalls`); res-gated counters sit inside the existing
  `res_active`/`enabled()` branches so step-0 adds ~zero work —
  the step-0 leg still gets `pops`/`ecalls` for free.

## 2. Emission — `route_prepared` timing block (~5494) + exit

- Per-iteration: after `iter_stats.push`, inside `if timing`,
  snapshot `res_hist.stats.totals()`, diff against the previous
  iteration's `ResTotals`, print one line:
  `drt: res iter={it} pops={} ecalls={} ecalls_res={} edges_priced={} cells_edge={} keys_edge={} gets={} cells_attach={} keys_attach={} attach_cands={} cells_write={} keys_write={} fhits={} demand_keys={} map_len={}`.
- Iteration 0's "delta" is vs a zeroed `ResTotals` (iteration 1
  runs before any `apply` — `pricing()` false, res counters ~0,
  `pops`/`ecalls`/`fhits` live).
- Exit: `drt: res totals …` beside the `drt: occ-scan totals`
  block (~5555).
- Kill-safe cumulative: append `res pops={} ecalls={} gets={} att={}`
  to the two `drt:   net[…]/N` prints (~5324 hard arm, ~5362
  parallel arm) — they already fire per slow net; the last line
  before a kill is the counter state at kill time.

No `main.rs` change: nothing enters the census JSON; stderr only.

## 3. Optional deltas — only the profile-picked ones

### R1 — per-attempt `edge_cost` memo

```rust
struct NetRun<'t> {
    // …existing fields…
    /// Per-attempt `edge_cost` memo — `edge_cost` is pure within
    /// one `route_one_net` attempt (occ snapshot + frozen res_hist
    /// + per-attempt constants), so repeat evaluations of `eidx`
    /// across PQ re-pushes and `extend_once` rounds reuse the
    /// result. Fresh per attempt via `NetRun::new`; the `NoPath`
    /// diagnostic keeps calling `edge_cost` directly (it reads
    /// `hits`).
    cost_cache: HashMap<u32, Option<u32>>,
}
```

`extend_once` consults `self.cost_cache` before calling
`edge_cost`, inserts after. Counters `cost_calls`/`cost_hits` ride
the same `ResStats` slot array (added only if R1 lands — keep the
slot struct's field list stable by reserving two fields up front
or accepting a second instrumentation touch; prefer reserving).

### R2a — quantum scale

```rust
pub const RES_HIST_QUANTUM_SCALE: i32 = 1; // >1 coarsens cells()
```

Applied in `ResHist::new` as `q * RES_HIST_QUANTUM_SCALE` (floor
1). Opt-in outputs only; step-0 untouched (`quantum` is built
even at step 0 but never read — `pricing()` false — so scaling
it is unobservable at step 0 either way; still gate the multiply
behind `step > 0` for clarity if desired, or leave unconditional
— pick at implementation, record choice).

### R3a — term cap

```rust
pub const RES_TERM_CAP: u32 = /* justified vs OCC_PENALTY +
    hist·HIST_STEP scale in results.md */;
```

`extra = extra.saturating_add(min(step·sum, RES_TERM_CAP))` at the
two sum sites (`edge_cost` ~1368, `try_pin_paint` ×2). Applies to
opt-in only.

### R2b — dense store (largest delta)

`ResHist.map` type changes; `get`/`apply`/`cells` signatures
unchanged. `cells()` gains a nonzero-only enumeration mode for
the read path while `cells_sorted` keeps full enumeration —
see `options.md` R2c trap. Unit pins touching `hist.map`
directly (`test_res_hist_*` fixtures ~7720, ~8789) move to the
new accessor.

## 4. Unchanged surfaces

- `ResKey`, `ResHist::{enabled, pricing, get, apply}` signatures.
- `MazeConfig.res_hist_step`, `RES_HIST_STEP`,
  `RES_HIST_STEP_DEFAULT`, `RES_HIST_CAP`, CLI `--res-hist-step`.
- `record_hits`/`ResCtx`/`CellPairCache`/`fallback_line_keys` —
  write side untouched unless the profile names it dominant
  (then only counter additions, no mechanism change expected).
- `route_one_net`/`try_pin_paint`/`extend_once`/`edge_cost`
  signatures — counters ride `&ResHist`, not new params (the
  R1 memo adds a `NetRun` field, not a param).
- `tests/drt.rs` — instrumentation commit adds no route-level
  pins (`tests.md` §2).

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/tests/drt.rs` (fix-dependent pins only)
- `kurena/tasks/drt-res-hist-read-cost/design/`
