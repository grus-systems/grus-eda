# drt-jpeg-residual-census — overview

Measurement + test-infrastructure ticket: extend the
`probe_unrouted` root-cause census to **jpeg** — the one routed
design in the suite that has never been censused — on HEAD
(v0.18.17 tree, `crates/` identical to the
`drt-s4-posture-eval-head` CLI legs' tree). jpeg carries the
largest absolute unrouted residual in the suite:

| posture (both `--max-iters 2` capped) | unrouted nets | unrouted pins | `NoPath` | `Unattachable` |
|---|---|---|---|---|
| s4+displacer (`s4-i2`, best measured) | **4,123** | **22,302** | 21,347 | 955 |
| shipped default (`default-i2`) | 12,647 | 22,719 | 16,613 | 6,106 |

The question is the same one the picorv32 arc answered
(`drt-neg-attach-stub` → `drt-neg-wave-postb1` →
`drt-neg-attach-residual`): is the residual **geometric floor**
(immovable walls — done) or **negotiation-addressable** (named
movable owners, window exhaustion, attach-stage deaths)? jpeg's
scale (giant nets — clk 4,376 pins / 3.4M-node graph, ena 3,357 /
2.4M, `_41211_` 2,149 / 1.75M) may expose classes picorv32 never
reached, and its 16 GB-host probe feasibility is genuinely
unknown — the spec's infeasibility clause is treated as a real
branch, not boilerplate.

## What this ticket is NOT

- No routing-behavior change. `probe.rs`/`maze.rs` stay
  untouched unless a jpeg-scale census gap forces it (justify
  in legs.md §gaps — current expectation: **none**).
- No fix implementation. The verdict names the dominant class
  and any suggested mechanism becomes a *named follow-up*.
- No version bump (test + docs only — the
  `drt-s4-drc-regression`/`drt-s4-posture-eval-head` precedent).

## Postures and byte-identity anchors

Both jpeg legs carry the explicit `--max-iters 2` cap (the
`s4-i2`/`default-i2` eval-head naming). CLI anchors, all from
the committed extracts `tests/designs/jpeg/
jpeg.drt.s4-posture-eval-head.{s4-i2,default-i2}.log` and the
HEAD DEFs in the main checkout's
`tests/designs/jpeg/runs/drt-s4-posture-eval-head/`:

| leg | `MazeConfig` delta vs `default()` | unrouted | iters | DEF sha256 |
|---|---|---|---|---|
| `test_unrouted_probe_jpeg_s4` | `max_iters: 2, res_hist_step: 4, ripup: Displacer` | 4,123 | 14 (3 ext windows @2/6/10) | `9661816a…92d1` (48,393,971 B) |
| `test_unrouted_probe_jpeg` | `max_iters: 2` | 12,647 | 2 | `43f146a1…3e64` (31,953,147 B) |

`max_iters` is a **literal** bound to the CLI cap — same
convention as `s4_leg_for`'s literal `res_hist_step: 4` (the
leg name says i2 and must not silently track a future default
change). The two test legs reproduce the two CLI routes
byte-identically; the DEF sha256 assert is the in-test proof,
`cmp`/`shasum` against the runs/ DEFs is the external check.

## Naming decision (deliberate, recorded)

Sibling convention is bare-name = shipped-default posture,
`_s4` = s4+displacer (`test_unrouted_probe_{gcd,picorv32}` vs
`..._s4`). jpeg follows it: **`test_unrouted_probe_jpeg` =
default-i2** (the "shipped-default leg run if affordable" of
spec bullet 2) and **`test_unrouted_probe_jpeg_s4` = s4-i2**
(the required census leg of bullet 2). The spec's "add
`test_unrouted_probe_jpeg` (and an s4 variant if needed)" maps
cleanly: the s4 variant IS needed because the census target is
the s4 posture.

**Filter footgun (documented in legs.md + measurement.md):**
the libtest filter `test_unrouted_probe_jpeg` substring-matches
*both* tests — one invocation would init both `OnceLock`s and
run two jpeg routes + two probes concurrently on a 16 GB host.
Each leg runs in its own invocation under its exact name; the
default leg additionally documents `--skip` usage.

## Feasibility posture (the honest part)

- Host: **16 GB RAM, 10 cores** (this machine, measured
  `sysctl`). The s4-i2 CLI route alone took ~4.0 h wall
  (`route_ms` 14,452,839 ms); resident post-route footprint is
  unmeasured — expected several GB (42,445 routed nets' geometry
  + 166,102-pin attach census + 4.8M-entry iter maps).
- Probe cost model: `probe_unrouted` re-runs **one**
  `route_one_net` per unrouted net (no iteration loop) over a
  `par_iter` — per-net cost ≈ graph rebuild + topo/adj + one
  wave attempt. Reference: picorv32-s4 probe was 56 s for
  752 nets / 2,536 pins; jpeg nets are 10–100× larger and there
  are 4,123 of them, including (very likely) clk/ena/`_41211_`
  whose single-attempt wave searches ran 200–600 s each inside
  the route. Estimate: **~0.5–3 h probe wall at 4 threads** —
  genuinely uncertain; that is why the leg is chunked (legs.md
  §chunked probe) so partial evidence lands before any
  process-killing failure.
- Memory: per-probe-worker transient ≈ one net's
  graph+topo+adj+wave — clk-scale ~0.5–1.5 GB. Sibling legs
  pass `threads=0` (rayon default = 10 workers); jpeg caps the
  probe pool at **`JPEG_PROBE_THREADS = 4`** (test-side arg,
  probe output is thread-count invariant — ordered
  `par_iter().collect()`, per-net independence). Peak estimate
  ≈ resident (~4–7 GB) + 4×~1 GB ≈ 8–11 GB — inside 16 GB with
  margin; the chunked canary measures real RSS before the bulk
  chunks run.
- Infeasibility branch (spec bullet 5): if the full probe
  cannot complete, the deliverable is the leg + the chunk
  summaries already printed + the measured limit (probe_ms at
  death, peak RSS, nets completed) recorded in results.md —
  never a silent scope shrink.

## Doc map

- `legs.md` — test plumbing: OnceLocks, cfg literals, chunked
  probe design, census call sequence, pre-registered asserts,
  const pins, run commands.
- `measurement.md` — attended-run protocol, artifact dirs,
  extract ERE, sanity anchors, RSS/time instrumentation.
- `steps.md` — work packages and commit plan.
- `decision.md` — pre-registered decision rules (verdict
  criteria, default-leg affordability, infeasibility branch).
