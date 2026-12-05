# drt-neg-wave-frontier-clean: attribute wave deaths with clean frontiers

`drt-blocker-ext-w4` (merged, revert-to-3) closed the window-count
line: `ATTACH_EXT_MAX_WINDOWS = 3` is the measured sweet spot —
picorv32 s4 unrouted stands at **790 nets / 2,300 pins** on the
s4+displacer posture. The `WX|` wave-pin census
(`tests/drt.rs` ~3000, buckets Attributed / AttachUnseen /
NoFrontierArc / **FrontierClean** / BlockedNoHit) still names an
unexplained population: on picorv32 s4, **`frontier_clean` = 344
pins** — wave-pin postmortem pins whose frontier arcs were
evaluated (`arcs_eval > 0`) yet **zero were blocked**
(`arcs_blocked == 0`), and the wave still died. If no frontier
arc was blocked, the wave should have kept expanding — so these
pins point at a *non-congestion* wave-death mechanism: PQ/node
budget exhaustion, all-frontier-arcs-already-seen topology, a
search cap, or a bookkeeping gap in the postmortem itself.

This is primarily an **attribution ticket** — Phase A names the
mechanism with per-pin numbers; a bounded Phase-B fix ships only
if the mechanism is routing-relevant and bounded. A documented
named-residual conclusion is an acceptable outcome.

## Scope

1. **Phase A (observational)**: for `frontier_clean` pins on
   picorv32 s4 (and gcd s4 for contrast), record *why* the wave
   stopped despite clean frontier arcs — candidates: PQ pop
   budget / node cap hit, frontier arcs all targeting
   already-`seen` nodes, `extend_once` round limit, attach-stage
   handoff failure, or postmortem miscount (`arcs_eval`/
   `arcs_blocked` semantics). Per-pin evidence, not aggregates
   alone.
2. **Phase B (bounded fix, conditional)**: only if Phase A names
   a fixable routing mechanism — e.g. a postmortem miscount
   (correct the census), a search-budget artifact (bounded
   headroom), or a real reachability gap. Deterministic,
   bounded, `BothParties` byte-identical unless justified.
3. **Measure**: picorv32 s4 primary + gcd s4 + steered-default /
   gcd default non-regression controls; unrouted census, class
   recounts, digests/xxh3 before/after.

## Hard constraints

- Phase A is observational-only (no routing-decision reads).
- If Phase B ships: output may change on displacer postures;
  determinism (double-run byte-identical DEF), unrouted nets
  must not increase on any measured posture, no new DRC/antenna
  findings vs same-posture pre-change DEF (same-rule instance
  growth on legitimately changed routes acceptable if
  disclosed).
- Probe legs keep passing — class recounts are evidence.
- Long legs in the **main checkout** `runs/` dirs — never
  `.kurena/wt/` (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (wave expand/death
  path, `extend_once`, postmortem inputs)
- `crates/grus-eda-core/tests/drt.rs` (`wave_pins` postmortem,
  `wave_pin_bucket`, `WX|` census ~3000–3230)
- `crates/grus-eda-core/src/drt/probe.rs` (only if pairing needs
  new fields)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
