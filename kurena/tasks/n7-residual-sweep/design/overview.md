# n7-residual-sweep — overview

The N7 arc closed its headline residual (`inst_feed_total_w`
+17.4 % → −0.11 % at `CYCLIC_MAX_SWEEPS = 96`, v0.18.18) but left a
pre-registered inventory of seven smaller named residuals spread
across `docs/roadmap.md` (N7 section), `docs/status.md` (N7 row),
and `docs/results.md` (the 2026-12-08 `n7-cyclic-iterate` entry and
the AP3/AP4 entries). This ticket sweeps them in two phases:

- **Phase A (required)** — a magnitude census. Every inventory item
  is measured *first* against its tolerance/golden on committed
  trajectory/golden data or the smallest exercising fixture, and
  verdicted `bounded-fixable` / `named-residual-sharpen` /
  `out-of-scope`. No `crates/` change ships from Phase A.
- **Phase B (conditional)** — at most one bounded fix, only for the
  single best `bounded-fixable` item, and only if it clears the
  gates in `phase-b.md`. Otherwise the landing is measurement-only:
  the census in `docs/results.md`, sharpened residual text in
  `docs/status.md`/`docs/roadmap.md`, no `crates/` change, no
  version bump.

## The inventory (spec/goal.md, verbatim scope)

1. Per-pin cap misses at `CYCLIC_MAX_SWEEPS = 96`
   (`_05254_/Y`, `_05257_/Y`, `_08961_/X` density misses;
   `_08961_`/`_09581_`/`_05257_` `prob_one` misses;
   `_04922_/Y` converged zero-trickle row). Adaptive per-net/per-SCC
   cap is a candidate mechanism *to evaluate*, gated on the
   trajectory data supporting distinct k* — it does (see
   `census.md` item 1), so the evaluation is in scope.
2. zero-wire-parasitics switching term (gcd VCD/SAIF context).
3. state-weighted `when` leakage attribution (mbw-named; gcd
   +23 %-class group row).
4. per-pin/per-net annotation gap (`s_full` `y`).
5. `unknown`-net `prob_one: Some(0.0)` / `when`-literal semantics.
6. Unmeasured precedence choices (`user`-vs-dump,
   `-pins`-vs-`-input_ports`, duplicate `-pins` last-wins).
7. OpenSTA `user`-under-`input N` accounting.

## Docs of record

- `preregistration.md` — verdict categories, per-item decision
  rules, the Phase-B selection gate. **Committed before any
  measurement leg runs** (acceptance requirement).
- `census.md` — the per-item census: identity, committed priors,
  measurement plan, and the census table filled during Phase A.
- `measurement.md` — every leg: commands, fixtures, `cmp` gates,
  consistency checks, census-fill procedure.
- `instrumentation.md` — ephemeral patch specs (reverted before
  landing unless Phase B ships them).
- `phase-b.md` — the conditional fix protocol and landing shapes.
- `steps.md` — implementation order.
- `verification.md` — final gates.

## Non-goals

- No new golden *committed* in Phase A unless an item needs one
  (item 5's `mbwu` fixture is the only planned candidate; probes
  for items 5–6 stay ephemeral under `/tmp` + a scratch dir).
- No second fix. "At most one" is a hard cap — if two items are
  `bounded-fixable`, the selection rule in `preregistration.md`
  picks one and the other is recorded `named-residual-sharpen` with
  its measured magnitude.
- No OpenSTA source reading (GPL boundary unchanged — tool outputs
  and published descriptions only).
- No per-pin activity *model* change for item 4: the gap is a
  pin-read vs net-value divergence by design; matching it is a
  model change, not a bounded fix.

## Files

- `kurena/tasks/n7-residual-sweep/design/` — this document set +
  `census.md` filled during Phase A.
- `crates/grus-eda-core/src/activity.rs`,
  `crates/grus-eda-core/src/power.rs` — Phase B only (or ephemeral
  instrumentation, reverted).
- `crates/grus-eda-core/tests/irdrop.rs` — Phase B golden re-pin
  surface only if a fix moves `inst_feed_total_w`.
- `tests/designs/microbench/` — possible `mbwu.*` fixture +
  ephemeral probe scripts (committed only if Phase B needs the
  golden).
- `tests/designs/gcd/power/`, `tests/designs/picorv32/` —
  untouched; all leg artifacts stay in `/tmp`.
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md` —
  always.
- `Cargo.toml`, `Cargo.lock` — Phase B version bump only, same
  commit as the functional change.
