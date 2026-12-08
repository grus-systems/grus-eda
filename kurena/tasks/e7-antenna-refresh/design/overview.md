# e7-antenna-refresh — overview

Artifact + docs refresh only: **no router/DRC code changes**. The
ours-side routed DEFs and their `check_drt_ours.sh` goldens were
last emitted before the wave-steer-default / negotiation /
blocker-extension / preset work landed, so the antenna and
Magic `lef_expressible` surfaces they record are stale. This
ticket regenerates both DEFs at HEAD (v0.18.20 tree, release
binary, `generate_drt_ours.sh` default posture — `OccMode::
Enabled`, `MAX_ITERS = 8`, wave-steer on, no extra flags),
re-scores them in the pinned container, measures the
`drc::antenna` sibling check on the new DEFs, and rewrites the
named residuals in `docs/e7-drc.md` §20 / `docs/status.md` /
`docs/results.md`.

## Current state (measured on this worktree, 2026-12-09)

| surface | gcd | picorv32 |
|---|---|---|
| committed `*.drt.ours.routed.def` | tracked, emit @ `02d6ce4` (`drt-wave-steer-default`, `grus_eda_version` 0.18.0), sha256_16 `ec48baaf68881b1f`, 190,843 B | **gitignored, absent on disk**; last emit @ `e19101b` (`drt-attach-probes`, version 0.16.2), old DEF sha256_16 `e545e3803ba40cc4`, 4,815,127 B |
| committed `*.drt.ours.reference.json` | tracked, same emit | tracked (391 KB), same stale emit |
| emit census (`guided=` line) | `routed=199 unrouted=70`, `route_ms=2401`, `iterations=8` | `routed=4607 unrouted=2137`, `unguided=67`, `route_ms=2755283` (~46 min), `iterations=8` |
| OpenROAD `check_antennas` on our DEF | 0 net / 0 pin | **115 net / 184 pin** (`antenna_per_net` 115 entries) |
| Magic `lef_expressible` nonzero (`ours`) | none | `li.3`=19, `met1.2`=150 — pinned in `PINNED_LEF_RESIDUALS` (`tests/drt.rs:8277`) |
| Magic `count_total` / `magic_only` | 305 / nwell 6/120/300 (all inherited) | 8104 / nwell 242/2756/8084 (all inherited) |
| `delta.antenna_violations` vs delegated / baseline | 0 / 0 | +269 / +261 |
| `ours_router` version stamp | 0.18.0 | 0.16.2 |

Since the picorv32 emit (v0.16.2) the router changed substantially:
`drt-provisional-attach`, `drt-res-hist`, `drt-wave-steer` +
`-bounded` + `-default` (wave-steer is now default-on with the
bounded `RelativeMin` surcharge), `drt-quality-preset`,
negotiation mechanisms (`drt-neg-attach-stub/-residual`,
`drt-neg-wave-*`, `drt-blocker-ext-w3/w4(+postb1)`),
`drt-attach-probes`, `drt-closure-cost/-pairs`,
`perf-drt-res-hist-mem`, `perf-drt-jpeg-2`. The default-posture
emit bytes are *expected* to differ; whether they do is measured,
not assumed (`test_e2e_ours_def_deterministic_gcd` is the cheap
pre-flight oracle).

## The two antenna surfaces — measure both, name which is which

1. **OpenROAD `check_antennas` on our DEF** — automatic inside
   `check_drt_ours.sh` step A; lands in the JSON's `openroad`
   block (`antenna_violations`, `antenna_pin_violations`,
   `antenna_per_net`) plus the `delta` block vs the committed
   `delegated`/`baseline` variants of `<d>.drt.reference.json`.
2. **Our `drc::antenna` checker on our DEF** — `grus-eda drc
   --tlef … --lef … --def <d>.drt.ours.routed.def --json
   runs/drt-ours/grus_drc.<d>.json` on the host release binary.
   This is the surface `docs/e7-drc.md` §20 calls "untested" for
   `picorv32.drt.ours` — today only `picorv32.routed.def`
   (OpenROAD's route, 19/19 exact join) and
   `gcd.drt.ours.routed.def` (0/0, `gcd_drt_ours_counts`) are
   covered. Outputs stay in gitignored `runs/`; numbers are
   transcribed into `docs/results.md` and §20.

The per-net join "vs `antenna_per_net` where comparable" is:
our `AntennaJsonReport` (net → pin labels → violated layers)
joined against the **same DEF's** `openroad.antenna_per_net`
(OpenROAD checker, same input) — the join method is the one
`picorv32_per_net_matches_reference` (`drc/antenna.rs`) already
implements for `picorv32.routed.def`.

## Work packages (detail in steps.md)

- **WP0 pre-flight** — inputs present (placed.def seeded,
  guide, drc/drt reference JSONs, PDK, docker image), release
  build, snapshot committed gcd DEF bytes for the diff.
- **WP1 picorv32 emit, detached** — `generate_drt_ours.sh
  picorv32` (no `--verify`; see decisions.md) backgrounded
  immediately after the build so the multi-hour leg overlaps
  all other work. Poll `runs/drt-ours/`.
- **WP2 gcd emit + verify** — `generate_drt_ours.sh gcd
  --verify`; `OURS-DETERMINISTIC` expected; DEF byte-diff vs
  the WP0 snapshot explained per-net if it moved.
- **WP3 check legs** — `check_drt_ours.sh gcd`, then
  `check_drt_ours.sh picorv32` once its DEF exists; both
  regenerate `<d>.drt.ours.reference.json`.
- **WP4 `grus-eda drc` ours runs** — both DEFs, JSON to
  `runs/drt-ours/`; antenna counts + per-net join vs
  `openroad.antenna_per_net`.
- **WP5 dependent-golden repin (conditional)** — if Magic
  `lef_expressible` counts moved, update `PINNED_LEF_RESIDUALS`
  and the stale v0.12.9 comments in `tests/drt.rs` in the same
  commit as the JSON (acceptance: "dependent goldens updated
  consistently"). `gcd_drt_ours_counts` (0/0) is the only
  code-side pin that can break; a nonzero result is a finding,
  not something to edit around.
- **WP6 docs** — `docs/results.md` entry, `docs/e7-drc.md` §20,
  `docs/e6-drt.md` §9 status line, `docs/status.md` E7 row +
  numbered-gap item + Last-updated prepend; run record under
  `design/`.
- **WP7 gate** — `cargo test --workspace --profile verify` +
  clippy `-D warnings`.

## Key decisions (detail in decisions.md)

1. **picorv32 `--verify` is not run by default.** The spec
   releases it ("`--verify` is NOT required — record which
   verify arms ran"); the v0.16.2 emit alone was ~46 min
   `route_ms`, a verify pair ~1.5–2× that plus build, against a
   7,200 s kurena per-subprocess cap and a "multi-hour
   detached leg" framing. gcd `--verify` (seconds-scale route)
   is the determinism arm; picorv32's is recorded as not-run
   with the reason, matching the v0.16.2 precedent.
2. **Repinning `PINNED_LEF_RESIDUALS` is in scope** — it is a
   dependent golden, not router/DRC code; the "no code changes"
   clause covers `src/`, not measured test pins.
3. **No new committed test or golden for the picorv32 ours
   antenna surface** — the DEF is a multi-hour gitignored
   artifact; the numbers are recorded in docs per the spec.
4. **Fallback honored** — if the picorv32 emit cannot complete
   in the run window, land gcd + docs and record the picorv32
   leg as pending with the exact reproduction command; never
   fake the surface.

## Risks / stop conditions

- picorv32 emit exceeds the run window → WP1 fallback (above).
- `generate_drt_ours.sh picorv32` exits nonzero (self-DRC
  findings > pinned tolerance 3, maze failure) → correctness
  finding: record emit log tail + census, do not fix, land gcd
  + pending note.
- `check_drt_ours.sh` step E aborts (new unclassified Magic
  name, census-join failure, missing marker) → investigate;
  a genuine emit/grammar regression is a named finding, not a
  docs problem.
- Docker/Colima or the pinned image unavailable → pre-flight
  failure; report, do not substitute a different image.
- gcd DEF byte-divergence that cannot be attributed to a
  named intervening change → stop and record; do not commit an
  unexplained golden.

## Files

- `tests/designs/gcd/gcd.drt.ours.routed.def` (committed — only if regenerated bytes differ)
- `tests/designs/gcd/gcd.drt.ours.reference.json`
- `tests/designs/picorv32/picorv32.drt.ours.routed.def` (gitignored — regenerated on disk)
- `tests/designs/picorv32/picorv32.drt.ours.reference.json`
- `tests/designs/gcd/runs/drt-ours/` (gitignored emit/check/drt logs)
- `tests/designs/picorv32/runs/drt-ours/` (gitignored emit/check/drt logs)
- `crates/grus-eda-core/tests/drt.rs` (conditional — `PINNED_LEF_RESIDUALS` + stale emit-citation comments, only if `lef_expressible` counts moved)
- `docs/results.md`
- `docs/e7-drc.md`
- `docs/e6-drt.md` (one-clause §9 status refresh — decisions.md §5)
- `docs/status.md`
- `kurena/tasks/e7-antenna-refresh/design/`
