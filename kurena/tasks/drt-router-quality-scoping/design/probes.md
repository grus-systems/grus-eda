# probes — artifact bootstrap and cross-validation

measurement.md fixes the legs and the cmp-clean protocol; this
file fixes **which artifacts are the measured DEFs/logs** and
how they get into this worktree. Run from the worktree root;
`PDK_ROOT` defaults to `~/.ciel` as the sibling scripts resolve.

Unlike `drt-antenna-attrib`, **no container legs are needed** —
every Phase-A input is committed or host-side.

## Verified inputs (this session, 2026-12-10)

| artifact | state | sha256 check |
|---|---|---|
| `tests/designs/picorv32/picorv32.routed.def` | on disk, 7,021,765 B | sha256_16 `9f5bf14bee45454a` == `picorv32.drc.reference.json` `input_def_sha_prefix`/`size` and `picorv32.drt.reference.json` `prior_routed_def` + `variants.baseline.routed_def` — **the committed OpenROAD DEF; use as-is** |
| `tests/designs/picorv32/picorv32.drt.ours.routed.def` | **absent** (gitignored) | — |
| ours DEF | sibling worktrees `.kurena/wt/e7-antenna-refresh` and `.kurena/wt/drt-antenna-attrib`, 5,380,125 B | sha256 `cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8` == committed `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` — **the golden's exact input** |
| ours emit log | `.kurena/wt/e7-antenna-refresh/tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log` (188,529 B) — carries the `wirelength_um`/`via.*`/`iter_*`/`unrouted_*` census lines | same emit that produced the DEF |
| `picorv32.placed.def` / `picorv32.guide` | on disk (placed 1,738,906 B; guide committed, sha256_16 `7c3d09779b8fc58e`) | guide sha == `ours_router.guide.sha256_16` |
| reference JSONs | `picorv32.drt.ours.reference.json`, `picorv32.drt.reference.json`, `picorv32.drc.reference.json` committed | — |
| s4 census extract | `picorv32.drt.neg-wave-postb1.s4.log` committed | `NW|` class lines are the leg-4 sample frame |
| gcd pair | `gcd.routed.def`, `gcd.drt.ours.routed.def`, `gcd.placed.def`, `gcd.guide` all committed | control needs no bootstrap |
| TLEF/LEF | `$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/{techlef,lef}/` | same paths `generate_drt_ours.sh` uses |

`E7WT=/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/e7-antenna-refresh`

## WP0 bootstrap

```
# 1. ours DEF — sha must match the committed golden's recorded input
shasum -a 256 "$E7WT/tests/designs/picorv32/picorv32.drt.ours.routed.def"
# expect cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8
#    and size 5,380,125 (input_def_sha_prefix cc96fe38a035446d)
```

- **Match** → copy:
  - the DEF → `tests/designs/picorv32/picorv32.drt.ours.routed.def`
  - `$E7WT/tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log`
    → `tests/designs/picorv32/runs/drt-quality-scoping/sibling/picorv32.drt.ours.log`
    (the emit log is a *leg input* — the L3a census reads its
    `iter_*`/`unrouted_*`/`wirelength_um ours=` lines as
    router-internal context; the C2 hard anchors are the
    committed `def_metrics`/`variants` JSONs, not this log —
    legs.md §C2/L3a).
- **Mismatch or absent** → emit fallback (decision.md §3):
  `bash tests/designs/generate_drt_ours.sh picorv32` detached
  (~12 min; self-DRC exits VIOLATIONS findings=4 > tolerance —
  expected, DEF still written; record exit), then
  `bash tests/designs/check_drt_ours.sh picorv32` (~2.5 min;
  regenerates the committed JSON — `git diff` must be empty or
  the diff is a finding). A resulting DEF sha ≠ `cc96fe38…` is a
  **route-drift stop condition**.
- Decomposition inputs verified present: `picorv32.guide`,
  `picorv32.placed.def`, `picorv32.drt.ours.reference.json`,
  `picorv32.drt.reference.json`, `picorv32.drc.reference.json`,
  `picorv32.drt.neg-wave-postb1.s4.log`, TLEF/LEF under
  `$PDK_ROOT/sky130A`.
- `cargo build --release -p grus-eda` (the trajectory legs and
  any Phase B use the release binary; the test legs build
  `--release` themselves).
- Docker/Colima: **not required** — no OpenROAD legs.

## Leg-of-record naming (measurement.md §2–§4)

`RUN=tests/designs/picorv32/runs/drt-quality-scoping`

- `route_quality_census.py` ×2 → `census.picorv32.run{1,2}.{json,md}`
  (+ `census.gcd.run1.{json,md}` control, `census.iter<N>.run<R>.json`
  per trajectory DEF).
- `floor_spotcheck.py` ×2 per frame → `spot.s4.run{1,2}.{json,md}`,
  `spot.default.run{1,2}.{json,md}`.
- Test legs → `census.default.log`, `census.s4.log` (the `IS|`/
  `CQ|`/`PQ|`/`PQW|`/`PW|` dumps).
- Trajectory → `iter<N>.run<R>.{def,log}` for N ∈ {1,2,4}.

## Cross-validation against prior artifacts

- The s4 dump's `PW|` wall reads vs committed
  `picorv32.drt.neg-wave-postb1.s4.log` `NW|` columns on sampled
  pins — hard anchor (legs.md §L4).
- `IS|` aggregates vs committed `iter_progress`/`iter_prov` —
  hard anchor.
- Census C2 anchors vs committed `def_metrics`/`variants`
  reference JSONs (wirelength/via totals, violating sets,
  unrouted list) — hard anchors; the emit log is L3a context
  only (legs.md §C2/L3a).
- Fresh census on the sibling DEF vs any prior decomposition
  numbers in `docs/results.md` — consistency check, not a gate.

## gcd smoke (before picorv32 legs)

`route_quality_census.py` on the committed gcd pair once —
cheap parser-exercise control before spending the picorv32
legs; expect zero antenna violations (violating-split arms
degenerate gracefully — noted, not an error).
