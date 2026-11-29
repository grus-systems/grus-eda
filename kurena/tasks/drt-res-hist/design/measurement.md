# measurement — K2 sweep, plateau metric, record

Acceptance requires numbers, not claims. All route legs run
`target/release/grus-eda` (build once: `cargo build --release -p
grus-eda`); invocation shape per prior entries —
`grus-eda drt --tech ... --def ... --def-units ... --top ...
--occ enabled --threads N` plus the new `--res-hist-step N` for sweep
legs. Confirm exact flags against `docs/results.md`'s most recent
drt entry and `DrtArgs` in `crates/grus-eda/src/main.rs` at
implementation time; record the literal command in the results entry.

## 1. Plateau metric (acceptance, before/after)

Metric: `iter_stats.prov_collisions` **tail** — the last-3-iteration
values per design — from `maze_census`-style stderr (`iter_prov`)
or the census test's printed table, for:

- gcd: `tests/drt.rs` leg (un-ignored, runs in verify profile too —
  capture from a release run for the entry).
- picorv32: `#[ignore]`d leg — detached run, ~1 h class.

"Before" = the recorded tails at the ticket's base commit (the
2026-11-29 `drt-unrouted-analysis`/`drt-scale-memory` entries and the
current `iter_prov` prints — transcribe, don't re-run the base unless
a log rotated away).

Record per design: full `prov_collisions` series + tail-3 + whether
the series is monotone-descending to 0, plateaus nonzero, or —
the escalation trigger — **rises** after iter 1.

**§2.4 escalation rule** (`e6-negotiation.md`): if the after-tail is
not ≤ the before-tail, or the series rises, the displacer-rip-up
fallback is *reported in results.md as the named next mechanism* —
do not silently ship a worse plateau, and do not implement the
displacer here (out of scope). A flat-but-nonzero plateau that is
strictly below baseline is an acceptable outcome to record honestly.

## 2. K2 sweep — RES_HIST_STEP ∈ {4, 8, 16, 32}

Per value × per design (gcd + picorv32): one release `grus-eda drt`
run. Record `unrouted` count and `route_ms` (the CLI's
`elapsed_route_ms`); also capture `iter_prov` tail per value — the
sweep's purpose is choosing the step that best shrinks the plateau
without exploding runtime/rip-ups. Picorv32 legs are detached
(~1 h each × 4 = the long pole; start them first, gcd legs are
minutes). Table goes in results.md verbatim.

Chosen value = the smallest step whose plateau tail and unrouted are
not worse than neighbors', tie-broken toward 8 (the spec's initial
guess) — record the reasoning in one line. If 8 wins, `RES_HIST_STEP`
stays 8 and `--res-hist-step` remains a sweep/debug knob (default
unchanged → goldens/determinism unaffected by its existence).

If a sweep value changes the *chosen* constant, set
`RES_HIST_STEP`/`MazeConfig` default to it **before** the golden
regen and digest pins — goldens must reflect the shipped value.

## 3. Default-config record (the shipped step)

One release run per design at the chosen step, recording:

- `unrouted` net count (vs base)
- `route_ms`
- `iter_stats.prov_collisions` full series + tail
- peak RSS — same method as the 2026-11-28/29 baseline entries
  (`/usr/bin/time -l` maxrss or `GRUS_DRT_MEM=1`'s `drt: mem post_route
  rss=` line — use whichever the cited baseline used; transcribe the
  method name into the entry)
- `GRUS_DRT_TIMING=1` `commit=` elapsed — the write-side cost
  visibility (`probe_collisions`+`shape_cells` demand runs inside the
  serial commit phase; this line is the before/after for it)

## 4. Determinism

- `test_rayon_route_determinism` + `test_maze_determinism` green in
  verify profile (structural — read-only `&ResHist` in `par_iter`).
- Release spot-check: same design+step at `--threads 1` vs `--threads
  8` (or `RAYON_NUM_THREADS`) → identical `route_digest` printed by
  the census/`--verify` path; record both digests in the entry. gcd
  suffices for the spot-check (picorv32 covered by the ignored test
  when run).

## 5. Write-side cost watch

`commit=` regression vs base is expected (demand computation is new
serial work — ~4 `shape_cells` + 2 set intersections per foreign
hit). If it exceeds ~2× base commit time on picorv32, the named
fallbacks in order: (a) per-`record_hits`-call foreign-bbox cache,
(b) route-level `(layer, rect)`-keyed cells cache (owner-agnostic —
the same foreign geometry recurs across iterations), (c) report the
number honestly and let the reviewer decide. Read-side cost shows up
in `route_ms`/search time — iteration-1 is free (`pricing()` false),
so regression concentrates in iters 2+.

## 6. Goldens

`tests/designs/generate_drt_ours.sh gcd` →
`check_drt_ours.sh gcd` must pass byte-equal; commit both regenerated
files. picorv32 per `overview.md` Files note. The golden diff itself
(routed DEF changes) is expected — the *script* must reproduce it,
that's the pin.
