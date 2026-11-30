# measurement — legs, commands, and the results.md skeleton

Machine context for every number: this host — Apple M4 Mac mini
(Mac16,10), 10 cores, 16 GB, macOS 27.2.x — the same machine the
drt-res-hist entries measured on. **The jpeg baseline (30.5 h) ran on
an M1 Pro**; absolute jpeg wall times are scale markers, not
like-for-like rows (`docs/benchmarks.md` comparability warning).
Phase *shares* and per-net costs transfer; total wall does not.

`route_ms` covers `route_nets_with_progress` only (premark → topos →
iterations → patch → collision censuses). Emit (`apply_routes`,
`write_routed_def`) and self-DRC sit outside it inside wall — the
CLI already prints `drt: emit_apply` / `drt: emit_write`; self-DRC is
the wall residual.

## Legs

All legs: `cargo build --release -p grus-eda`, then

```sh
PDK_TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
PDK_LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
```

`tests/designs/picorv32/picorv32.placed.def` is gitignored —
regenerate via `tests/designs/picorv32/generate_ref.sh` if absent
(`require()`-style legs fail loudly, never skip).

### L1 — picorv32 real route, instrumented (~1 h)

```sh
GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 target/release/grus-eda drt \
  --tlef "$PDK_TLEF" --lef "$PDK_LEF" \
  --def tests/designs/picorv32/picorv32.placed.def \
  --guide tests/designs/picorv32/picorv32.guide \
  --out-def /tmp/picorv32.drt.timing.def --no-self-drc
```

Yields the full phase split at 6.7 K-net scale **including the real
serial hard arm** (iter-8 `commit=` carries it) — the calibration
anchor for every jpeg probe number.

### L2 — picorv32 probe (~1 h)

L1 + `GRUS_DRT_HARD_PROBE=1`. Same searches under hard pricing
against the iter-7-entry snapshot, parallel + serial commit pass.
Delta vs L1 = the serial-interleave residual (evolving occupancy,
commit_route rasterization under growth, lost parallelism) at a
scale where both numbers are cheap. Also yields the probe leg's own
`route_ms`/census for the determinism check in
[verification.md](verification.md).

### L3 — jpeg probe leg (primary; detached, est. hours)

```sh
GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 GRUS_DRT_HARD_PROBE=1 \
  target/release/grus-eda drt \
  --tlef "$PDK_TLEF" --lef "$PDK_LEF" \
  --def tests/designs/jpeg/jpeg.placed.def \
  --guide tests/designs/jpeg/jpeg.guide \
  --out-def /tmp/jpeg.drt.probe.def --no-self-drc --max-iters 8
```

This is the jpeg phase split of record:

- **Real** soft iterations 1–7 (snapshot search + ordered commit,
  per-iter `drt: phases` lines) — the bad set is already frozen
  (~41.3 K from iter 3), so per-iter cost is near-constant and the
  seven measured points bound the whole soft phase directly.
- **Probe** iteration 8: every bad net's `route_one_net(hard=true)`
  against entry occupancy, parallel across the pool — per-net phase
  attribution *including* the `clk`/`ena`/`ddin[*]` cluster — then
  the serial `commit_route` pass times rasterization under growing
  occupancy.
- `drt: hard done` + top-24 table names the sinks; `drt: census`,
  `drt: min-area patch`, `drt: emit_*` close the split; wall −
  route_ms − emit ≈ self-DRC/load residual (self-DRC skipped on this
  leg — the probe DEF is not a route; emit timing still recorded).

**Leg justification** (acceptance item 1): the serial hard arm is
the suspected wall and a real re-run costs ~20–30 h on this host.
The probe measures the identical searches (`hard=true`, same
occupancy entry state, same per-net work) at ~1/threads wall; the
only unmeasured component — serial interleave (commit_route under
evolving occ, occupancy-growth pruning, lost parallelism) — is
bounded by L1-vs-L2 on picorv32 and reported as a calibrated
residual, not assumed. If the fix plausibly cuts hours, one real
jpeg re-run may still be run — decision recorded in results.md.

### L3′ — jpeg probe fallback (`--max-iters 3`)

If L3's soft phase overruns the session budget, restart with
`--max-iters 3`: iterations 1–2 soft (real) then the probe on the
iter-3-entry state. `iter_progress` shows bad = 41,402 vs the
frozen 41,342 (0.15 % larger) and `hist`/`res_hist` are inert under
`hard` (hit_verdict blocks before pricing; `res_active` is `!hard`
gated), so per-net hard costs are representative; only the
occupancy contents differ (three fewer rip-up rounds). Costs two
soft iters instead of seven. Record which leg produced each number.

### L4 — after-fix legs

Repeat **L3 (same command, same flags)** plus L1/L2 on the fix
binary; gcd legs per [verification.md](verification.md). Deltas are
same-leg comparisons — never cross-leg.

## results.md entry skeleton

Dated entry `### YYYY-MM-DD — perf-drt-jpeg: jpeg route phase split
+ <fix name|irreducible verdict>`:

1. Machine + legs table (leg, command flags, wall, route_ms, peak
   RSS) — mark probe legs as artifacts explicitly.
2. Phase-split table: premark_obs / topos / per-iter search /
   per-iter commit(probe vs route) / hard-or-probe arm
   (graph+adj+route_one_net sub-phases+commit) / patch / census /
   emit / residual — with the leg each number came from.
3. Top-sink table: top-24 hard/probe nets verbatim (name, pins,
   nodes, edges, elapsed, sub-phase split) + the aggregate share of
   the named phase.
4. Occ-scan totals from the `drt: iter` lines (wire_calls,
   rect_calls, ivs_visited, hits_pushed) — the occupancy-scan
   evidence row.
5. Before/after: same-leg wall + phase deltas; identity evidence
   (digests, DEF sha, census) per verification.md.
6. Honest residual: what remains serial/irreducible, and the named
   follow-up (negotiation quality vs micro-optimization).

`docs/benchmarks.md` gains one scale-marker row update (jpeg route
wall before → after, leg named) — not a regression row.
