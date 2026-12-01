# profile — instrumentation and measurement protocol

> **Status @ `fd108d0`:** executed — legs A/B/C ran, the split
> is recorded in `docs/results.md` (2026-12-01 entry), and the
> post-fix legs are inventoried in `resume.md` §2. This file
> remains the record of *how* the profile was taken.

What to measure, with what mechanism, and how each observable feeds
the `options.md` decision matrix. Nothing here changes routing
output: counters are atomic adds on the `ScanStats` precedent
("a handful of slot-local adds per query, below timer noise"),
emission is `GRUS_DRT_TIMING`-gated stderr only.

## 1. Counters — `ResStats`

New census beside `ResHist` in `maze.rs`, same shape as
`ScanStats` (`STAT_SLOTS`/`STAT_TICKET`/`STAT_SLOT` TLS slot,
`#[repr(align(64))]` slots, unconditional `fetch_add`, totals read
by summing slots). It lives **inside `ResHist`** as
`stats: ResStats` — every site that needs it already holds
`&ResHist` (`edge_cost`, `extend_once`, `try_pin_paint`,
`record_hits` via `ResCtx.hist`, `route_prepared`), so no signature
changes; `ResHist` stays `Sync` (`assert_sync_send` pin covers it)
and `#[derive(Default)]` keeps working via a manual
`impl Default for ResStats` (the `ScanStats` pattern).

Counters (names indicative; one `AtomicU64` each):

| counter | incremented at | question it answers |
|---|---|---|
| `pops` | `extend_once` PQ pop | wave expansion volume per iteration |
| `ecalls` | `edge_cost` entry | edge evaluations (≈ pops × out-degree) |
| `ecalls_res` | `edge_cost` when `res_active` | how much of the wave pays res work |
| `edges_priced` | `edge_cost` reaching the sort/dedup/sum block (`hit_verdict == Some && res_active`) | priced edges that actually pay `get()`s |
| `cells_edge` / `cells_attach` / `cells_write` | `ResHist::cells` call sites: `edge_cost` / `try_pin_paint` / `cells_sorted` | which side enumerates |
| `keys_edge` / `keys_attach` / `keys_write` | `cells()` output delta, per site | enumeration volume per priced unit |
| `gets` | `res_hist.get()` | hash-lookup volume (the suspected hot op) |
| `attach_cands` | `try_pin_paint` candidate pushed with `res_active` | attach-side priced volume |
| `fhits` | `record_hits` per foreign `Net`/`Pin` hit | write-side demand volume |
| `demand_keys` | `ResHist::apply`, `+= demand.len()` | contested-cell count applied per iter |

Site attribution for `cells_*`: `cells()` takes a small
`CellSite`-style tag (or the three call-site groups bump their own
counter around the call — pick whichever is smaller; the
`cells_sorted` write path is one call site). `keys` counts are
bulk-added per `cells()` call as `out.len()` deltas — never
per-key, matching the `ScanStats` bulk-add rule.

`map.len()` needs no counter — `route_prepared` reads the field
directly for the per-iteration print.

If the chosen fix adds the per-attempt `edge_cost` memo
(`options.md` R1), two more counters land with it:
`cost_calls`/`cost_hits` — they measure the re-evaluation rate the
memo removes, on step-0 *and* step-4.

## 2. Emission — three channels

1. **Per-iteration deltas.** `route_prepared` keeps a
   `ResTotals` snapshot; inside the existing `if timing` block
   after `iter_stats.push`, print one `drt: res iter={it} …` line
   with this iteration's deltas plus `map_len`. Completed
   iterations get exact per-iter splits.
2. **Final totals.** A `drt: res totals …` line beside the
   `drt: occ-scan totals` block at `route_prepared` exit.
3. **Kill-safe cumulative.** Append a compact cumulative snapshot
   (`res pops={} ecalls={} gets={} att={}` — the fields that
   distinguish the diseases) to the existing `drt:   net[…]/N`
   timing prints in *both* arms (hard serial ~line 5320, parallel
   `map_init` ~line 5358). Those prints already fire for slow nets
   and every 500th index; under step-4's slowdown most attempts
   exceed the 500 ms threshold, giving a dense time series. The
   last line before a kill is the counter state at kill time —
   subtract the iter-1-end snapshot for the iter-2 partial.

`ResStats::totals() -> ResTotals` (plain `u64` struct) is the shared
reader; per-iter deltas are `now.field - prev.field`. Printing is
the only gated part; counting is unconditional so the step-0 leg
produces the baseline census for free.

## 3. The three legs

All legs: release `cargo build --release -p grus-eda`,
`GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1`, the committed sweep invocation
(`--tlef <nom.tlef> --lef <sky130_fd_sc_hd.lef> --def
<d>.placed.def --guide <d>.guide --out-def <out>
--reference <d>.drt.reference.json --no-self-drc
[--res-hist-step N]`). Machine context recorded verbatim per
`docs/results.md` convention. Wall times are contended if legs
overlap — run them sequentially where wall matters; counts are
contention-immune.

**Leg A — gcd step-4, full** (~minutes): proves the counters on a
leg that finishes, gives complete per-iteration deltas on a
congested-but-small design, and re-measures the gcd gain on the
*merged* tree for the first time.

**Leg B — picorv32 step-0, full** (~45–55 min): the acceptance
baseline AND the counter baseline — `pops`/`ecalls` count every
iteration; the res-read counters (`gets`, `cells_*`,
`attach_cands`, `edges_priced`) stay ~0 at step-0 by the existing
gates, and `demand_keys` stays 0 (`enabled()` false). This leg's
`route_ms`/RSS/unrouted/`iter_prov` is the comparison column for
every later step-4 leg.

**Leg C — picorv32 step-4, bounded + sampled** (the profile):

```sh
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef $TLEF --lef $LEF --def picorv32.placed.def \
  --guide picorv32.guide --out-def /tmp/pico.res4.def \
  --reference picorv32.drt.reference.json --no-self-drc \
  --res-hist-step 4 > /tmp/pico.res4.log 2>&1 &
PID=$!
# wait for the `drt: iter 1` stderr line (iter-1 complete),
# then during iter-2:
sample $PID 60 -file /tmp/pico.res4.s1.txt   # repeat 2–3× spaced
# kill when: iter-2 has run ≥ ~30 min AND ≥2 samples AND the
# per-net prints show counter growth — or if it completes, better.
```

Kill criteria (pick first that holds): iter-2 completes (full
data); ~45 min of iter-2 elapsed with ≥3 `sample` windows and a
clear counter-growth trend; or samples+counts already name a single
dominant class unambiguously. Record kill wall time, last cumulative
counters, `sample` collapsed stacks, iter-1 `search=`/`commit=`
times, and the per-net completion rate (prints/min → projected
iter-2 wall). Label the entry "picorv32 step-4 partial (iter-2
window, killed)" — the `drt-occupancy-ds` honesty convention.

`sample` collapses per-symbol; if release inlining folds
`cells`/`get` into `edge_cost`, name the residue and lean on the
counter split — never manufacture a share (same rule as
drt-occupancy-ds §2).

## 4. What each observable decides

| observation | reading | points to |
|---|---|---|
| `pops`/`ecalls` iter-2 ≫ iter-1 and ≫ step-0 same-iter | wave expansion — cost landscape distortion | `options.md` R3 family (term cap, coarser quantum, region restriction); per-call fixes insufficient alone |
| `pops`/`ecalls` near baseline, `gets`+`keys`+cells large per priced edge | per-call read cost | R2 family (dense store, quantum, layer gate) + R1 if re-evals high |
| `ecalls` ≫ pops×degree or multi-round `extend_once` overlap | edge re-evaluation | R1 memo — output-invariant, helps step-0 too |
| `cells_attach`/`attach_cands` dominant | `try_pin_paint` path | same R2 fixes (shared `cells()`); possibly candidate-score caching |
| `fhits`/`demand_keys`/`commit=` dominant | write side (already 7.7× on iter-1) | dense store helps `apply`/intersections too; otherwise bounded — not the iter-2 suspect |
| `sample` top frames | wall-clock attribution inside unfinished iter | confirms which counter class is hot; inlining residue named |

The gcd leg cross-checks: its step-4 completes, so its per-iter
deltas must show the same *shape* (which counters grow with `step`)
even if magnitudes differ — a sanity check on the instrumentation
itself.

## 5. `docs/results.md` — the pre-fix entry

Dated entry appended **before** the fix commit, containing: machine
context; the three legs' raw numbers; the counter table per leg;
the `sample` attribution; the named hotspot class; and the fix
chosen with the decision-matrix row that selected it. Failed or
killed legs stay in the log with cause (AGENTS §2).
