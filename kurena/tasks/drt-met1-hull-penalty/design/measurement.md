# drt-met1-hull-penalty — measurement

## Captures

| artifact | path | provenance |
|---|---|---|
| ours picorv32 DEF (reference) | `tests/designs/picorv32/picorv32.drt.ours.routed.def` (gitignored) | copied from sibling `../drt-antenna-attrib` or `../e7-antenna-refresh` after sha check `cc96fe38a035446d` / 5,380,125 B == `picorv32.drt.ours.reference.json` |
| ours picorv32 log | sibling `…/runs/drt-ours/picorv32.drt.ours.log` | same provenance |
| committed routed DEFs | `tests/designs/gcd/gcd.drt.ours.routed.def` (on disk); picorv32 ours DEF per above | `cmp` targets for masked controls |
| placed/guide/TLEF/LEF | `tests/designs/<d>/<d>.{placed.def,guide}` + `~/.ciel/sky130A` TLEF/LEF (same paths as `generate_drt_ours.sh`) | committed + PDK cache |
| probe DEFs/logs/census/drc | `tests/designs/<d>/runs/drt-met1-hull-penalty/` (gitignored) | emitted this run |
| census JSONs | `runs/drt-met1-hull-penalty/<d>.<arm>.census.json` | `met1_underuse_census.py --single-def` |
| drc JSONs | `runs/drt-met1-hull-penalty/<d>.<arm>.drc.json` | `grus-eda drc --json` |
| patch diff | `runs/drt-met1-hull-penalty/phase-a.patch` + `git diff` capture | working-tree patch, verbatim in run-record |

## Joins

- Arm-vs-baseline: same design's `masked` leg vs each priced leg;
  picorv32 additionally vs the committed posture anchors in
  decision.md §2.
- `unrouted`: emit-log count **joined** to census
  `unrouted_count` (guide-aware) — disagreement is an integrity
  failure, not a rounding choice.
- `met2plus_share` gate uses the census field verbatim
  (`LOW_PLUS_UPPER` = {met2,met3,met4,met5} wire-µm / total) — the
  same definition that produced the 0.8910 baseline.
- `antenna_nets`/`findings_total`: `grus-eda drc --json` on the
  arm DEF — the identical checker `self_drc` runs in-emit, applied
  post-hoc so probe emits can use `--no-self-drc`.
- `hull_masked` emit-log counter verifies the arm posture reached
  graph build (met1 contribution must be ~0 on unmasked arms).

## Integrity gates (before any table is committed)

- **Inertness** (decision.md §4): masked controls reproduce
  committed/baseline artifacts — gcd `cmp`, picorv32 `cmp` vs
  sha-verified sibling, aes numbers vs §2 anchors.
- **Per-leg determinism**: N emits per leg `cmp`-identical.
- **Census instrument**: `met1_underuse_census.py` ×2 per DEF →
  `cmp` clean (sorted keys, fixed precision — already
  deterministic by construction; verified once per design, then
  per-arm spot check).
- **DRC instrument**: `grus-eda drc --json` is a pure function of
  (DEF, LEF, TLEF) — single run per DEF suffices; the committed
  baseline DEF's per-rule composition is pinned in WP0 as the §3.4
  reference.
- **Anchor reproduction**: masked-leg census `met1_share`/
  `met2plus_share`/`unrouted_count` must equal decision.md §2
  anchors on picorv32 (0.0970/0.8910/1,814) and gcd unrouted=70 —
  a masked-leg deviation means the patch's off-state drifted.
- **Patch hygiene**: `git status` shows `crates/` modifications
  only from the Phase-A patch; nothing staged; patch diff captured
  verbatim to run-record before arms; full revert verified by
  `git diff` empty + rebuild + one masked emit `cmp`-equal if any
  doubt.
- **Build/test**: `cargo test --workspace --profile verify` +
  clippy `-D warnings` green on the patched tree before arm emits
  (the patch must not break existing pins — masked posture is the
  default everywhere it matters).

## Runtimes (honest, recorded per leg in run-record)

- picorv32 emit: ~12 min masked, ~15–20 min unmasked (graph grows
  ~+57% met1 nodes); ×7–9 legs ≈ 1.5–2.5 h detached.
- gcd emit ~4 s; aes ~5 min; census seconds–tens-of-seconds per
  DEF; `drc --json` seconds per DEF.
- `cargo build --release -p grus-eda` once per patch revision.
- Divergences and reruns recorded verbatim; no silent retries.

## Docs surfaces

`docs/results.md` dated entry (arm table + verdict + runtimes +
ran-vs-pending), `docs/e6-drt.md` follow-up note under the
met1-underuse material, `docs/status.md` one-line status update —
spec'd in `docs.md`.
