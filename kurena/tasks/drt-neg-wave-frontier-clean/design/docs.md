# drt-neg-wave-frontier-clean — Docs

## `docs/results.md` — appended entry (chronological, end of file)

Dated entry carrying the acceptance's core deliverable — the
mechanism named with numbers:

- **Baseline reconciliation**: the spec's `frontier_clean=344`
  is the pre-`drt-blocker-ext-w3` `drt.neg-wave-residual` log
  snapshot; the shipped w3-keep-3/w4-reverted posture pins
  **288** on the identical 790/2431 route. State both, use 288
  as the live baseline.
- **Phase-A record**: `RoundDiag`/`WaveDeath`/`PocketWall`/
  `WavePinDiag` pocket fields/`IterStat.wave` shapes, where
  they hook, observational-only argument.
- **Death outcomes**: `WD|` exhausted vs backtrack counts
  overall + `WI|` per-iteration table — the budget/cap/round
  exclusion evidenced by counters, not just code audit.
- **Partition + per-pin evidence**: `reached`/`seen`/
  `unreached_seen`/`boundary_nodes` sizes; `wall_hops`
  distribution on `pocket_clean` pins; `attach_frontier` /
  `attach_reached` anomaly counts (expected 0).
- **Bucket migration**: before/after `WX|` lines —
  `frontier_clean` 288 → `pocket_clean` (true class),
  `frontier_clean` residue ≈ 0; per-cause recounts.
- **Pocket-wall census**: kind distribution (Obs/ObsPin/Net/
  Pin), unattributed kind-2 `Net` owners vs the ext/attach
  universe overlap — the C2 trigger evidence.
- **Decision**: branch taken (C0/C1/C2/C3) + the gate numbers
  that selected it.
- **Before/after tables**: unrouted nets/pins, class recounts,
  census lines, route_digest/DEF xxh3, DRC/antenna — all four
  postures.
- Prove-red record, what was run vs not (name every leg +
  duration class; picorv32 s4 ~45 min attended).

## `docs/e6-drt.md`

- §7 probe/root-cause + unrouted taxonomy: the wave-death
  postmortem paragraph gains the `R`/`seen`/`U` partition —
  `R` = `dstamp==stamp` wave-settled set, `seen` =
  occupancy-blind tree component, `U` = unreached pocket;
  the corrected frontier definition (the `R→U` cut, not the
  pin's attach arcs); `wave_death`/`WavePinDiag` pocket
  fields/`IterStat.wave` records; the 8-bucket taxonomy
  (`reached_attach`/redefined `frontier_clean`/`pocket_clean`/
  `other_clean`).
- The `WavePinDiag`/`blockers` pairing paragraph: note the
  attach-centric 1-hop horizon limitation and that
  `pocket_clean` pins' walls live `wall_hops ≥ 2` arcs
  upstream, named by `PocketWall` records.

## `docs/e6-negotiation.md`

- §2.4 rip-up / bad-set section: the wave-side ext union —
  if C2 ships, pocket-wall kind-2 owners join the union
  (bounded, same window cap, displacer-gated); if C1/C3, the
  named residual with its evidence pointer to results.md
  (the walls the 1-hop postmortem cannot see).

## `docs/status.md`

- Header "Last updated" line per convention.
- E6 row: residual figures post-measurement — picorv32 s4
  unrouted nets/pins, `neg_wave`/pocket-clean population,
  the named mechanism (or "named residual: <mechanism>" if
  C3), and the corrected `frontier_clean`/`pocket_clean`
  census counts.

## Committed extracts (`.log` convention)

Per prior tickets — trim to legs actually re-run, include
the new census sections (`WD|`/`WI|`/re-bucketed `WX|`):

- `tests/designs/gcd/gcd.drt.neg-wave-frontier-clean.s4.log`
- `tests/designs/gcd/gcd.drt.neg-wave-frontier-clean.default.log`
- `tests/designs/picorv32/picorv32.drt.neg-wave-frontier-clean.s4.log`
- `tests/designs/picorv32/picorv32.drt.neg-wave-frontier-clean.default-steer.log`

(If C3/C1-only: the Step-4/5 measurement legs' extracts — same
filenames; `.pre.log` baseline extracts stay uncommitted
scratch in `runs/` unless a prior convention commits them —
check `tests/designs/*/README` and the v0.18.12 extracts'
precedent before deciding.)

## Version

`Cargo.toml` `[workspace.package] version` 0.18.12 →
**0.18.13** (patch — observational census surface + possible
bounded quality fix) in the last code commit per AGENTS §5 —
the Phase-B commit if C2 ships, else the Phase-A/docs
commit. Same commit as the functional change, never separate.
