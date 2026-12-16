# drt-met1-underuse — measurement

## Captures

| artifact | path | provenance |
|---|---|---|
| ours routed DEF (picorv32) | `tests/designs/picorv32/picorv32.drt.ours.routed.def` (gitignored) | copied from sibling `e7-antenna-refresh` after sha check `cc96fe38a035446d…` / 5,380,125 B; or regenerated via `generate_drt_ours.sh picorv32` + sha-verify vs `picorv32.drt.ours.reference.json` |
| ours emit log | sibling `…/runs/drt-ours/picorv32.drt.ours.log` or regenerated | same provenance |
| oroute DEF | `tests/designs/picorv32/picorv32.routed.def` (committed-adjacent, sha `9f5bf14bee45454a`) | on disk, sha-verified vs `picorv32.drc.reference.json` |
| placed/guide/TLEF/LEF | `tests/designs/picorv32/picorv32.placed.def`, `picorv32.guide`, `~/.ciel/…/sky130A` TLEF+LEF (same paths as prior tickets) | committed + PDK cache |
| probe DEFs/logs | `tests/designs/{picorv32,gcd,aes}/runs/drt-met1-underuse/` (gitignored) | emitted this run |
| census tables | `runs/drt-met1-underuse/met1-*.{json,md}` | `met1_underuse_census.py` |
| router dumps | `MA\|`/`GN\|`/`GV\|` lines from `cargo test -p grus-eda-core --test drt -- --ignored --exact …` (one invocation, `--nocapture`) | test-side dumps |

## Joins

- ours vs oroute wirelength/layer tables: existing
  `route_quality_census.py` machinery — keep_geom segments,
  `dbu_per_micron=1000`, common-net join where names align
  (verify join key; record which was used).
- Entry-layer census: pin point → lowest layer with geometry
  within R=3 µm; same radius both DEFs.
- Tile map: same tile grid both DEFs + supply side.
- Probe arms: same design's baseline leg vs arm leg; unrouted
  delta vs that design's committed baseline (gcd: committed pair;
  aes: ours-side baseline emit needed — record it; picorv32:
  committed `unrouted=1814`-class baseline from reference JSON).

## Integrity gates (before any table is committed)

- wirelength + via totals per DEF vs committed `def_metrics`/
  `variants.baseline` (ours: `picorv32.drt.ours.reference.json`;
  oroute: `picorv32.drc.reference.json`) — mismatch → parser/drift
  finding, stop.
- violating-net sets + unrouted list reproduce committed anchors.
- census script run ×2 → `cmp` clean (deterministic ordering:
  sorted keys, fixed float precision).
- ours DEF sha == `cc96fe38a035446d…` before any ours-side table.
- test-leg route digests/literals unchanged (determinism).

## Runtimes (record actuals in run-record)

| leg | expected |
|---|---|
| `met1_underuse_census.py` tables | seconds–minutes (Python, ~10k cells) |
| gcd dump tests | seconds–minutes |
| picorv32 dump tests | ~7–12 min route (shared `leg_for`) + dumps |
| G-strip/G-boost emits (gcd) | seconds–minutes each |
| G-strip/G-boost emits (aes) | minutes each |
| C-cost emits (gcd, aes) | minutes each |
| picorv32 arm emit | ~12 min detached per arm; budget ≤2 arms |
| `cargo test --profile verify` + clippy | per workflow.toml |

Detached budget: ~1.5–2 h total; if exceeded, drop picorv32 arms
to pending-with-repro rather than fabricate.

## Docs surfaces

- `docs/results.md` — dated entry: verdict line, five metrics,
  hypothesis lines, probe-arm table (arm → met1 share Δ, unrouted
  Δ, runtimes), artifact shas, what ran vs pending.
- `docs/e6-drt.md` — layer-allocation subsection: supply/demand
  table summary, access-stack census result, cost audit table,
  counterfactual outcomes, verdict + named mechanism (or
  measurement-only note).
- `docs/status.md` — one-line status update for the met1
  underuse question.
- `kurena/tasks/drt-met1-underuse/design/run-record.md` — full
  tables, commands, shas, patch diffs (probe arms), revert
  evidence, verdict computation.
