# measurement — leg catalog and record contract

Rev 1. Machine: Apple M4 Mac mini (Mac16,10), 10 cores, 16 GB —
absolute `route_ms` is contention-inflated; **phase CPU-s shares,
work counters, DEF sha256, and same-session ratios are the
comparators** (the JS/JO precedent). `route_ms` covers
`route_nets_with_progress` only; emit/self-DRC sit outside — legs
use `--no-self-drc` where the census is not the subject.

```sh
PDK_TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
PDK_LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
```

Working dir for all legs: `tests/designs/jpeg/` (inputs
`jpeg.placed.def`, `jpeg.guide` — committed). Raw logs live under
`tests/designs/jpeg/runs/<leg>/` (**gitignored**); the committed
artifact per leg is a curated extract
`tests/designs/jpeg/jpeg.drt.perf-jpeg-2.<leg>.log` — the `drt:`
timing/mem/iter/phases/hard/hard-top/attach/res/phase lines, the
`guided=` census line, `unrouted_kinds`, `unrouted_blockers`, and
the `drt: probe` block if present — plus the out-def sha256 recorded
in `docs/results.md`.

## Carry-over: JS/JO already measured the resolved steered config

| leg | build | steer | `--max-iters` | `route_ms` | routed/unrouted |
|---|---|---|---|---|---|
| JS | `418003b` (v0.17.9+flip-prep) | `--wave-steer` | 2 | 4,365,711 | 33,921 / 12,647 |
| JO | same binary | OFF (pre-flip default) | 2 | 3,958,895 | 32,861 / 13,707 |

The only code delta `418003b..HEAD` is `02d6ce4` (default flip +
CLI plumbing — `MazeConfig::default().wave_steer` and flag
resolution; resolved steered config identical, OFF path untouched).
JS/JO are therefore **prior evidence for the v0.18.0 baselines**,
not substitutes for the HEAD legs below — HEAD legs (a) satisfy the
acceptance re-baseline literally, (b) anchor the B0-vs-B1
optimization A/B, (c) produce the committed extracts JS/JO lack
(their logs are gitignored).

## Leg catalog

### R1 — steered re-baseline (B0 anchor) — REQUIRED

```sh
GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 \
  grus-eda drt --def jpeg.placed.def --guide jpeg.guide \
  --out-def runs/perf-jpeg-2/r1.steer.def --no-self-drc \
  --max-iters 2 > runs/perf-jpeg-2/r1.steer.log 2>&1
sha256sum runs/perf-jpeg-2/r1.steer.def
```

- Bare argv = shipped default = steered `RelativeMin` (v0.18.0).
- Expected ≈ JS (`route_ms` 4,365,711 under 4-way contention;
  uncontended or differently-contended wall will differ — compare
  phase shares and counters, not wall).
- **Record:** per-iter `drt: phases`/`mem`/`iter`/`attach`/`res`/
  `phase` lines, iter-2 `drt: hard done` + full `drt: hard top`
  table, `guided=` census, `unrouted_kinds`/`unrouted_blockers`,
  peak RSS (`post_route rss=`), out-def sha256.
- **Stall verdict:** iter-2 `hard done` completing ≈2,900 s with
  `cl_pairs`≈169 M (vs pre-fix billions) and `closure`≈47 s is the
  "resolved by closure fix" determination; any recurrence gets the
  per-net `hard top` row named.
- This leg's DEF sha256 is the **B0 identity anchor** every
  optimization leg must reproduce byte-for-byte.

### R2 — OFF control — REQUIRED (same session as R1 where possible)

```sh
GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 \
  grus-eda drt --def jpeg.placed.def --guide jpeg.guide \
  --out-def runs/perf-jpeg-2/r2.off.def --no-self-drc \
  --max-iters 2 --no-wave-steer > runs/perf-jpeg-2/r2.off.log 2>&1
```

- Confirms the v0.18.0 OFF path on HEAD (JO is prior evidence;
  the flip touched only default resolution, but the leg is the
  same-session A/B half and the OFF identity anchor).
- Record the same extract set. Expect ≈ JO (`route_ms` 3,958,895,
  unrouted 13,707).

### R3 — negotiation-tail series — REQUIRED (detached, budget-independent of R1/R2)

```sh
GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 \
  grus-eda drt --def jpeg.placed.def --guide jpeg.guide \
  --out-def runs/perf-jpeg-2/r3.steer.i3.def --no-self-drc \
  --max-iters 3 > runs/perf-jpeg-2/r3.steer.i3.log 2>&1
```

- iters 1–2 soft (snapshot arm), iter-3 hard — yields the
  `bad`/`failed`/`prov`/`search`/`commit` series across **two**
  soft negotiations plus a hard-arm finish ([`tail.md`](tail.md)).
- Est. ~2–2.5 h wall (iter-1 ≈ 1,179 s search + iter-2 soft on
  bad=43 K + iter-3 hard on the shrunken bad set). Detached with
  incremental extract commits — **the IB-leg rule: commit each
  completed iteration's lines before starting the next leg, and
  record detached-leg ownership explicitly in `docs/results.md`**
  (kurena#39: legs must not outrun their own merge).
- If budget allows a fourth soft iteration, `--max-iters 4` is the
  follow-on; `--max-iters 3` is the required minimum for a series.

### R4 — `OccMode::Disabled` smoke — OPTIONAL

```sh
GRUS_DRT_TIMING=1 \
  grus-eda drt --def jpeg.placed.def --guide jpeg.guide \
  --out-def runs/perf-jpeg-2/r4.disabled.def --no-self-drc \
  --max-iters 2 --occ disabled > runs/perf-jpeg-2/r4.disabled.log 2>&1
```

- Only if budget allows; Disabled identity is already pinned by
  `GCD_OCC_OFF_DIGEST`-class test legs on small designs
  ([`invariants.md`](invariants.md)). Run B0-vs-B1, not vs Enabled.

### B-legs — optimization A/B (after each shipped candidate)

For every optimization commit, one steered `--max-iters 2` leg on
the new build (B1), same-session paired against R1 where wall is
claimed:

```sh
GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 \
  grus-eda drt --def jpeg.placed.def --guide jpeg.guide \
  --out-def runs/perf-jpeg-2/b1.steer.def --no-self-drc \
  --max-iters 2 > runs/perf-jpeg-2/b1.steer.log 2>&1
```

- **Gate:** `b1.steer.def` sha256 == R1's (output-invariant),
  census lines identical, work counters equal-or-lower with the
  delta explained by the mechanism (e.g., `pq_pops` may drop where
  dead MAX-hop exploration is skipped — documented per change).
- Wall delta claim requires same-session pairing (run B1 adjacent
  to a fresh B0 leg if R1 is stale); phase CPU-s shares are the
  contention-robust secondary evidence.
- `--max-iters 1` legs are **not** acceptable proxies — iter-1-only
  changes the iteration mix (hard arm arrives earlier, bad-set
  composition differs).

### P-leg — jpeg unrouted probe — OPTIONAL (budget-gated)

`#[ignore]`d `test_unrouted_probe_jpeg` in `tests/drt.rs`
(picorv32/gcd pattern): route steered `--max-iters 2`, then
`probe_unrouted` over `route_db.unrouted` (12,647 nets). Estimated
~1.3 h route + tens of minutes probe (par_iter; giant-net
rebuilds dominate). Only if the tail attribution needs
root-cause-class granularity beyond the blocker census — see
[`tail.md`](tail.md) §decision rules.

## Per-leg record contract (results.md entry per completed leg)

Each entry names: date, build commit, exact command, wall
`route_ms`, per-iter phase split table, `cl_*`/`steer_*`/`pq_pops`
counters, `hard top` table (iter-2+), RSS, DEF sha256, and the
stall/straggler/tail verdicts it feeds. Extracts commit
**incrementally** — a leg's extract lands in the same commit as
its results.md entry before the next long leg starts.

## Files

- `tests/designs/jpeg/` — leg extracts (`jpeg.drt.perf-jpeg-2.*.log`)
- `tests/designs/jpeg/runs/` — raw logs + DEFs (gitignored)
- `docs/results.md` — per-leg entries
