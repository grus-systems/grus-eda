# overview — perf-drt-res-hist-mem

Attribute and bound the picorv32 `--res-hist-step 4 --ripup-mode
displacer` memory blow-up. **Status: attribution and both fixes
landed, and the post-fix leg completed iter-8 on the 16 GB
host.** This revision covers only the record closeout the
2026-12-04 review memo requires — `docs.md` is the exact record
spec, `steps.md` the order, `tests.md` the one remaining pin.

## Outcome (measured — `docs/results.md` 2026-12-03/04 legs)

- **M1 attribution leg** (`tests/designs/picorv32/runs/
  drt-res-hist-mem/`, pre-fix census build): reproduced the
  blow-up — killed ~iter 6 at ~53 GB physical, vmmap peak
  31.3 GB, Malloc Small zones dominant → transient churn
  hoarded by the allocator, not a few live giants.
- **Fix A** `0c39ffe`: `record_hits` write path — `cells_sorted`
  returns a sorted dedup `Vec<ResKey>`, `intersect_sorted`
  merge-join replaces the per-hit `BTreeSet`, per-call `d`
  scratch reused, `ResHist::cells` pre-reserves (options.md
  A1+A2 in one change).
- **Post-fix-1 leg** (`runs/drt-res-hist-mem-postfix/`, fix A
  only): iters 1–4 clean, killed in the iter-5 search at ~31 GB
  vmmap peak — named the residual driver: `LayerPieces::add`
  re-generated every historical notch pair into `cand` per
  committed fill (`cl_pairs` 51–169 M/iter vs ~200–260 K
  `cl_fills`).
- **Fix B** `6d6a531`: the adjudicated-pair `seen` set moved
  into `LayerPieces`; `add` skips `cand.insert` for seen pairs.
- **Post-fix-2 leg** (`runs/drt-res-hist-mem-fix2/`, both
  fixes): **completed** — `iterations=8 guided=6744 routed=5292
  unrouted=1452 route_ms=7475236` (~2h04m), DEF sha256
  `3804c7bf…` (6,075,754 B — over the 1 MB threshold, so the
  digest + extract are the committed artifacts). vmmap
  phys_footprint peaked **43.9 GB**, 9.3 GB at exit; census
  `rss=` (`ru_maxrss` hi-water) flat at 11,856,642,048 B
  (~11.9 GB) from iter-6 `search_end` through `post_emit` — the
  ~30 GB footprint-vs-RSS gap is malloc retained-empty zones +
  swap, i.e. allocator-hoarded churn residue, not live state.
  unrouted 1452 vs steered-default leg CS 1814 (−19.9%).
- **Parity**: gcd DEF sha256 `facb82e3…` byte-identical across
  the census/fix/fix2 legs; `drt: res` + `drt: iter` counters
  identical; picorv32 iters 1–5 counters identical **except
  `cl_pairs`** (observational — it counts the eliminated churn).

## What remains (this design's scope)

1. `docs/results.md` — rewrite the 2026-12-04 entry's
   "in flight"/"provisional" tail with the completed-leg record
   (docs.md §1).
2. Commit extracts
   `tests/designs/picorv32/picorv32.drt.res-hist-mem.{m1,postfix}.log`
   from the main-checkout `route.log`s (docs.md §2).
3. `docs/e6-drt.md` §7 — extend the `GRUS_DRT_MEM` paragraph with
   the shipped census fields + post-fix bounds; `docs/status.md`
   — correct the v0.18.5 posture line that still claims a RAM
   floor (docs.md §3–4).
4. One cheap demand-equality unit pin for
   `cells_sorted`/`intersect_sorted` (tests.md) — the memo's
   "if cheap" clause is satisfied: every fixture seam already
   exists in `maze.rs`'s test module.
5. Final verify: `cargo test --workspace --profile verify` +
   `cargo clippy --workspace --all-targets -- -D warnings`.

## Hard constraints (unchanged, still binding)

- Output-invariant — already proven on gcd (DEF sha256 +
  counters) and picorv32 iters 1–5; **no further legs are
  required by this closeout**. Any new production-code change
  re-opens the gcd parity gate.
- No history rewrite: the `6d6a531` commit message's gate claim
  ("every `drt: res iter=` work counter and every `drt: iter`
  non-time counter identical") is literally accurate — `cl_pairs`
  lives on `drt: phases`/`drt: hard` lines and its body already
  discloses the observational counters. The correction of record
  is the explicit statement in results.md; do not amend or rebase
  the committed history.
- Long legs run in the **main checkout**
  (`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`,
  `tests/designs/*/runs/` gitignored) — none are planned; if one
  becomes necessary the rule stands (kurena#39).
- Committed extracts only; raw logs stay in gitignored `runs/`.
- `cargo test --workspace --profile verify` + clippy green on
  the final tree.

## Files

- `docs/results.md` — rewrite the 2026-12-04 entry tail (+ one
  pointer line in the 2026-12-03 entry).
- `docs/e6-drt.md` — §7 `GRUS_DRT_MEM` paragraph extension.
- `docs/status.md` — v0.18.5 posture-line correction.
- `tests/designs/picorv32/picorv32.drt.res-hist-mem.m1.log` —
  new committed extract (from `runs/drt-res-hist-mem/`).
- `tests/designs/picorv32/picorv32.drt.res-hist-mem.postfix.log` —
  new committed extract (from `runs/drt-res-hist-mem-fix2/`).
- `crates/grus-eda-core/src/drt/maze.rs` — test module only (the
  demand-equality pin); no production-code change.
- `kurena/tasks/perf-drt-res-hist-mem/design/` — this file set.

`attribution.md`, `census.md`, and `options.md` are the executed
design record — kept for provenance; their protocols already ran
and their results live in `docs/results.md` 2026-12-03/04.
