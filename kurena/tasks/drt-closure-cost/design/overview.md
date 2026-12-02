# drt-closure-cost — design overview

> Status: design stage. No code changes yet; this directory is the
> deliverable of the attribution-first scope item.

## Problem

`drt-wave-steer-bounded` (v0.17.8) made bounded `RelativeMin` steer
digest-identical to the unbounded variant and cut steered picorv32
`route_ms` 9,795,082 → 4,180,557, but the same-session OFF control
puts **BP/BO = 5.10×** — over the ≤1.5× default-on bound, so
`--wave-steer` stays opt-in. The residual is not the wave: hard-iter
`route=`3,536.2 s of which **`closure=`3,420.7 s**.

The prior ticket's working hypothesis — "`try_pin_paint` calls on the
steered route's redirected attaches" — is **wrong on the evidence
already committed**: on the steered hard iteration `attach=` is
~29 ms total while `closure=` is 3,420.7 s. The cost center is
`close_self_spacing` (the `'outer` attach/closure fixpoint), not
attach enumeration. This design attributes *that* cost before
choosing a fix.

## Recorded evidence (committed logs, no rerun needed)

Source: `tests/designs/picorv32/picorv32.drt.wave-steer-bounded.{bp,bo}.log`,
`tests/designs/gcd/gcd.drt.wave-steer-bounded.bg.log`,
`docs/results.md` 2026-12-01 entries.

### Iteration totals — hard iter (iter 8), picorv32

| leg | route | closure | attach | paint_calls | closure_calls |
|---|---|---|---|---|---|
| BP steered | 3,536.15 s | **3,420.72 s** | ~29 ms | 17,444 | 5,425 |
| BO OFF | 179.42 s | 79.71 s | ~36 ms | 17,745 | 5,468 |

`drt: phase totals close=`: BP 3,447.45 s vs BO 108.86 s — virtually
all closure cost sits in the hard iteration (iters 1–7 ≈ 4 s each).

**`closure_calls` are ~equal (5,425 vs 5,468).** The ~43× is per-call
/ per-net cost concentration, not call volume — the first acceptance
question is already half-answered by committed data.

### Per-net concentration — `drt: hard top` (iter 8)

BP (steered):

```
bi=4958 net=cpuregs[16][14] pins=4 nodes=1853 edges=3467
  elapsed=3341.12s pops=957 hop=69µs wave=1.29ms death=0ns
  attach=3.3µs closure=3341.11s
bi=5622 net=cpuregs[5][7]  pins=4 nodes=3093 edges=5820
  elapsed=79.17s  attach=5.3µs closure=79.17s
```

BO (OFF):

```
bi=5622 net=cpuregs[5][7] pins=4 nodes=3093 edges=5820
  elapsed=79.14s attach=7.5µs closure=79.14s
```

- `cpuregs[16][14]`: **routed under steer, `Unattachable` under OFF**
  (`pins=["_08686_/A0:Unattachable","_06590_/A1:Unattachable"]` in BO's
  unrouted list; absent from BP's). Steering made this net routable —
  and its committed geometry triggers a ~3,341 s closure. One net is
  97.7 % of BP's hard-iter closure and ~94 % of its `route=` wall
  (the hard arm is serial: `hard && !hard_probe` → one attempt at a
  time against live occupancy).
- `cpuregs[5][7]`: ~79 s closure in **both** legs — a pre-existing
  closure pathology, steer-independent. It is 99.3 % of BO's
  iter-8 closure, and in BO the net is `Unattachable` — the 79 s
  is spent in `'outer`/`close_self_spacing` *before* the net gives
  up, so the cost is paid on failing attempts too, not only on
  committed routes.
- `net[4593] net=clk pins=1598 nodes=1,192,719` is wave/hop-dominated
  (~104 s steered vs ~92 s OFF) — not the closure residual.
- gcd steered (BG): `dpath.a_lt_b$in1[12]` pins=6 nodes=3765
  edges=6949 elapsed=107.98 s, `closure=`107.97 s — 99.9 % of that
  leg's route time. Same disease, cheap reproduction.

### What the numbers already exclude

- `try_pin_paint` internals (`scan_stub` / `attach_verdict` /
  candidate sort / `tried_*` growth): `attach=` ≈ 3–8 µs **per
  pathological net**, ~30 ms per whole iteration. Enumeration volume
  is not the cost. (Counters still land to close this formally —
  acceptance requires the breakdown with numbers.)
- `probe_collisions`: commit-side, soft arm only; hard iter does not
  run it (`commit_probe=0` on hard rows).
- Call volume: `closure_calls` parity above.

## Mechanism hypothesis (to be confirmed by `attribution.md`)

`close_self_spacing` (`maze.rs` ~5361) rebuilds the piece set from
`hlines`/`vlines`/`vplaced`/pin shapes, then per layer runs a `'fp`
fixpoint: a `'fix` loop that re-sorts `ps` and re-walks **all**
`O(pieces²)` pairs after *every* admitted fill (`break 'pair` →
`ps.push` → rescan), then `close_voids` (`union::components` +
per-component `occ.scan_rect(window)` + `enclosed_voids`) which can
re-trigger `'fix`. `ClosureResult::Reject` returns mid-scan, drops
the pin's attach element into `tried_*`, and the `'outer` loop
repins + rebuilds + reruns the whole closure.

Prime suspects, in order:

1. **Fill cascade × full rescan** — `'fix` is O(fills × pairs);
   each fill can raise new notches → chains. A few-thousand-piece
   layer with hundreds–thousands of admitted fills reaches
   ~10³–10⁴ s.
2. **`'outer` Reject multiplication** — each Reject costs a full
   piece rebuild + fixpoint; candidate space is bounded but not
   small.
3. **`close_voids` per `'fp` round** — `components` +
   `scan_rect(window)` + `enclosed_voids(solid)` per drawn
   component; `solid` collects *all* foreign occupancy hits in the
   window.
4. **`try_fill`/`fill_admitted` volume** — each does 2–3
   `occ.scan_rect` + mask work; bounded by distinct notch pairs
   (`seen` dedups per call).

Steering's role is *exposure*, not inflation per se: it routes nets
OFF cannot (`cpuregs[16][14]`), and the steered tree/attach geometry
produces piece sets that trigger the cascade. `cpuregs[5][7]` proves
the defect exists OFF too — a general closure cost bug that steer
makes visible. A pure speedup (same fills, same Rejects, same
residuals) helps both legs and keeps every digest pin.

## Scope

1. **Attribute** — `ClosureStats` instrumentation through
   `close_self_spacing`/`close_voids`/`try_fill` + attach-side
   counters; emission on existing `GRUS_DRT_TIMING` channels;
   legs I1–I3 (`measurement.md`).
2. **Fix** — one bounded fix chosen by the attribution
   (`options.md`); output-invariant preferred; any route-affecting
   variant is `MazeConfig`-gated, default = current behavior.
3. **Measure** — same-session picorv32 steered A/B + OFF control,
   gcd smoke, artifacts committed per leg.
4. **Decide** — posture (default-on / opt-in / negative) vs the
   ≤1.5× BP/BO bound and census delta (`decision.md`).

## Files

Expected touch set (implementation stage; nothing outside
`kurena/tasks/drt-closure-cost/design/` is written in this stage):

- `crates/grus-eda-core/src/drt/maze.rs` — `RoutePhases`/`SlowNet`
  fields, `ClosureStats` plumbing, `close_self_spacing` /
  `close_voids` / `try_fill` counters, `try_pin_paint` attach
  counters, emission sites, the fix itself, unit pins
- `crates/grus-eda-core/src/drt/probe.rs` — only if a fix knob
  must reach `probe_unrouted`
- `crates/grus-eda/src/main.rs` — only if a route-affecting opt-in
  knob ships
- `crates/grus-eda-core/tests/drt.rs` — leg variants / integration
  pins
- `Cargo.toml`, `Cargo.lock` — patch bump (0.17.8 → 0.17.9) in the
  functional commit
- `tests/designs/gcd/`, `tests/designs/picorv32/` — committed leg
  log extracts
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` — records
- `kurena/tasks/drt-closure-cost/design/` — this file set
