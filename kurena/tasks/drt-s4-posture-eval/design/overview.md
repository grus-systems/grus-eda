# drt-s4-posture-eval — overview

Measurement-only ticket: run every routed test design under the
shipped default posture and the opt-in s4+displacer posture
(`--res-hist-step 4 --ripup-mode displacer`), record unrouted
nets/pins, `route_ms`, iterations fired (incl. blocker rip-up
extension windows), and `grus-eda drc` findings + antenna counts on
the emitted DEFs, then write the per-design decision table in
`docs/results.md`. **No routing-code changes.** The deliverable is
the decision table plus a named follow-up ticket (default-ization /
preset) or a named residual explaining why the posture stays
opt-in.

## Postures

| label | argv delta vs bare `grus-eda drt` | meaning |
|---|---|---|
| `default` | none (jpeg adds `--max-iters 2`) | shipped steered default: `occ=enabled`, `MAX_ITERS=8` (jpeg capped at the existing baseline's 2), `RES_HIST_STEP_DEFAULT=0`, `wave_steer` on, `steer_surcharge=relative-min`, `ripup=both-parties` |
| `s4` | `--res-hist-step 4 --ripup-mode displacer` (jpeg also `--max-iters 2`) | the opt-in quality-frontier posture; `displacer` can fire up to `ATTACH_EXT_MAX_WINDOWS=3` extension windows, each granting `ATTACH_EXT_SOFT_ITERS+1 = 4` iterations **on top of** `--max-iters` (`maze.rs` ~9155-9215, `docs/e6-drt.md` §const table) |

`RipupMode::Displacer` is the only consumer of the extension gate —
under `both-parties` `blocker_ext` is unreachable by construction
(pinned by `test_unrouted_probe_gcd`'s `assert!(leg.route.blocker_ext
.is_none())` and the w3/w4 posture non-regression legs).

## Leg matrix — 10 route legs + 10 DRC legs + 1 determinism rerun

| design | guided nets | default leg | s4 leg | same-head anchors |
|---|---|---|---|---|
| gcd | 269 | `default` | `s4` | unrouted 70 nets/84 pins; s4 12/23 (`test_unrouted_probe_{gcd,gcd_s4}` pinned literals, verify-suite green on this HEAD) |
| picorv32 | 6,744 | `default` | `s4` | 1,814/3,188; s4 790/2,431 (`*.blocker-ext-w4.*.log`, status.md E6 row) |
| aes | 9,039 | `default` | `s4` | none — 2026-11-28 entry predates the steer-default flip |
| ibex | 12,129 | `default` | `s4` | none — same caveat |
| jpeg | 46,568 | `default-i2` (`--max-iters 2`) | `s4-i2` (`--max-iters 2` + posture) | R1 `r1.steer`: routed 33,921 / unrouted 12,647 (perf-jpeg-2, v0.18.0 code — conditional anchor, see measurement.md §anchors) |

Unrouted **pins** on CLI legs = `unrouted_kinds NoPath +
Unattachable` (per-pin `FailKind` census, `main.rs` ~3068-3077) —
the same failed-pin set the probe legs count as `unrouted_pins`.
Unrouted **nets** = the `unrouted=` field of the emit census line.

## Key decisions (and rejected alternatives)

1. **CLI legs for all five designs — no probe-test legs.**
   `grus-eda drt` prints every acceptance field in one run
   (`guided/routed/unrouted/iterations/route_ms`,
   `unrouted_kinds`, `unrouted_blockers`, `iter_progress`/
   `iter_prov`, `drt: blocker-ext window=` under
   `GRUS_DRT_TIMING=1`) and emits the DEF that `grus-eda drc`
   consumes. The probe legs exist only for gcd/picorv32, do not
   print `iterations`, and only the s4 probes emit a DEF; adding
   probe legs for aes/ibex/jpeg would add `RoutedLeg` cells plus a
   second full route per design×posture (~2× wall) for census
   detail the acceptance does not require. The CLI route is proven
   byte-identical to the test-leg route (the s4 DEF `xxh3` pins
   "guard byte-identity against the CLI s4 leg's `--out-def`",
   `tests/drt.rs` ~2492-2502), so CLI counts are the same
   measurements. `crates/grus-eda-core/tests/drt.rs` stays
   untouched; the pinned probe literals serve as sanity anchors
   (measurement.md §anchors) — a CLI divergence from a pinned
   literal is a stop-and-investigate finding, not noise.
2. **Uniform `--no-self-drc` on every drt leg.** Self-DRC is the
   same 50-rule `lef_expressible` subset `grus-eda drc` runs, and
   the separate `drc` leg adds the antenna block — one DRC surface
   for all five designs. It also removes the picorv32
   `--self-drc-tolerance 3` special case and jpeg's emit-check
   wall. Route output is unaffected (post-emit check only).
3. **No `--reference` on drt legs.** The OpenROAD delegated-route
   delta is orthogonal to a posture-vs-posture comparison; both
   postures would print the same reference deltas. (`--reference`
   IS used on the `drc` legs where `<d>.drc.reference.json`
   exists — gcd, picorv32 — matching prior convention.)
4. **Serial legs only.** `route_ms` is single-process wall time;
   concurrent picorv32+-scale routes inflate it (the
   `drt-wave-steer-bounded` baseline was once contention-inflated
   ~4× — `drt-blocker-ext-w4/design/measurement.md` §preamble).
   DRC legs run between route legs, also serially.
5. **jpeg cap = `--max-iters 2` on both postures** — the cap the
   existing jpeg baseline uses (perf-jpeg-2 R1 steered /
   drt-wave-steer JS/JO legs). The s4 leg's extension windows can
   still push `iterations` to 14 (2 + 3×4); that is part of the
   posture being measured and is labeled `capped@2` + windows
   fired, per the spec's capped-leg clause.
6. **All run artifacts in the main checkout**
   `tests/designs/<d>/runs/drt-s4-posture-eval/` (gitignored —
   kurena#39), never `.kurena/wt/`; committed `.log` extracts are
   copied back into the worktree before each commit.

## Evidence surface per leg

- Route extract (committed): emit census line
  (`guided= routed= unrouted= … iterations= route_ms=`),
  `unrouted_kinds`, `unrouted_blockers`, `iter_progress`,
  `iter_prov`, `drt: blocker-ext window=` fires,
  `drt: phases`/`phase`/`hard done`/`res totals` cpu-sum lines,
  `drt: total` wall. Filtered verbatim — measurement.md §extract.
- DRC extract (committed): `DRC <d>: N rules, M findings`,
  per-rule rows, `claim boundary`, `antenna … net/pin violations`.
- Raw logs + emitted DEFs + `--json` DRC reports stay in
  `runs/drt-s4-posture-eval/` (gitignored).
- Determinism: gcd `s4` rerun DEF `cmp`-identical to the first
  s4 DEF (cheapest s4 leg, ~30–60 s including emit).

## Risks / honest-runtime notes

- **jpeg s4 wall is the long pole.** `--max-iters 2` bounds the
  base loop, but 3 extension windows add up to 12 iterations at
  jpeg's ~30–70 min/iteration scale — worst case many hours, vs
  ~1.7–1.9 h for the default leg. It runs last; window fires are
  visible live under `GRUS_DRT_TIMING=1`. If it threatens the
  run budget, surface to the user (kurena card) — do not kill it
  silently; the acceptance requires the number.
- **aes/ibex s4 are first-run postures** on designs whose
  2026-11-28 default baselines already showed negotiation
  plateaus (`iter_prov` fixed point, results.md ~11268-11294).
  Foreign-`Net` blockers dominate their unrouted census
  (`l1Net` top blocker), so extension windows will very likely
  fire — expect s4 wall ≳ default. Record actuals; a leg that
  fails or diverges is logged, not hidden (AGENTS §2).
- **route_ms is session-dependent** (picorv32 s4 recorded
  2.0–3.1 M ms across sessions). The decision table compares
  same-session pairs; cross-design absolute walls are context,
  not the comparator.
- **Main-checkout binary freshness**: `dev` == this worktree's
  base (`5f572a0`), and no routing code changes are expected —
  `cargo build --release -p grus-eda` in the main checkout before
  leg 1 is the only build step. If implementation unexpectedly
  touches routing code, the ticket's premise breaks — stop and
  re-scope via the kurena card.

## Files

- `docs/results.md` — per-design dated entries + the decision table (the deliverable)
- `docs/e6-drt.md` — posture recommendation recorded if the data supports one
- `docs/status.md` — E6 row / Last-updated line per the recommendation
- `tests/designs/*/*.drt.s4-posture-eval.*.log`, `tests/designs/*/*.drc.s4-posture-eval.*.log` — committed extracts
- `tests/designs/*/runs/drt-s4-posture-eval/` — raw logs, DEFs, DRC JSON (gitignored)
- `kurena/tasks/drt-s4-posture-eval/design/` — this design set
- `crates/grus-eda-core/tests/drt.rs` — **not expected to change** (only if a measurement gap emerges; see overview §1)
