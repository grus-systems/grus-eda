# pico-flow-ablation-probe — Overview

Measurement-only ablation: the `pico-flow-integration-probe`
(committed `tests/designs/picorv32/flow_integration_probe_census.json`)
showed the full grus-eda chain and the pure-OpenROAD reference
chain both complete on sky130 picorv32 with DRC 0, but diverge:

- wirelength **346,279.94 µm vs 325,997.28 µm** (+20,282.66 µm,
  +6.22 %)
- WNS setup **−1.933176 vs −1.774954 ns** (placement surface;
  routed surface −3.540186 vs −3.352542 ns)
- TNS setup **−106.579438 vs −95.967091 ns** (placement surface;
  routed surface −307.274215 vs −295.598718 ns)

Because the two chains differed in *every* upstream stage
(placement, CTS, guide generation), those numbers attribute the
gap to nothing. This probe decomposes it into per-stage **main
effects** by recombining grus-eda and OpenROAD stages on shared
intermediate artifacts. **Measurement only: no production
changes, no tuning, no claims beyond what the numbers say.**

The structural template is the sibling probe itself
(`flow_integration_probe.sh` + `emit_flow_integration_probe.py`,
design docs under `kurena/tasks/pico-flow-integration-probe/`):
chained stage captures, completion matrix, `first_blocking_class`,
identical-analysis comparison, capture invalidation, container
discipline. This probe reuses that architecture and capture
discipline; it does not modify the sibling harness or either
census.

## The three chains

All three end in OpenROAD `detailed_route` plus the identical
post-route analysis surface used by the flow-integration probe
(two clean openroad processes per leg: `estimate_parasitics
-placement` surface, then OpenRCX `extract_parasitics` + SPEF
round-trip surface).

```
chain-refval      committed picorv32.cts.def
                    -> detailed_placement (displacement census,
                       legalized DEF written)
                    -> global_route -congestion_iterations 100
                    -> detailed_route tail            [container]

chain-guide-iso   chain-refval's legalized post-CTS DEF  (shared!)
                    -> grus-eda route --guide-out      [host]
                    -> read_guides + detailed_route tail [container]

chain-cts-iso     committed picorv32.placed.def
                    -> grus-eda cts (sky130 defaults)  [host]
                    -> detailed_placement (displacement census,
                       legalized DEF written)
                    -> global_route -congestion_iterations 100
                    -> detailed_route tail            [container]
```

- **chain-refval** is an *exact re-run* of the sibling's
  `chain-ref` — same input, same stage sequence, same Tcl modulo
  output paths. Purpose: in-probe baseline + reproducibility
  check of the committed census; drift is itself a reported
  finding.
- **chain-guide-iso** swaps only the guide producer: grus-eda
  guides (generated on the *byte-identical* legalized DEF that
  chain-refval's `detailed_placement` wrote) + `read_guides`,
  instead of `global_route`. Same post-CTS input on both chains
  → the delta isolates guide generation.
- **chain-cts-iso** swaps only CTS: grus-eda `cts` on the
  committed reference placement (`picorv32.placed.def`, the same
  placement the committed `picorv32.cts.def` was built on) instead
  of the committed TritonCTS output; then the same
  DP → `global_route` → DRT tail. Same placement input → the
  delta isolates CTS.

## Spec-premise corrections (verified at planning)

1. **The "committed" picorv32 DEFs are not git-tracked.**
   `picorv32.{floorplan,placed,cts}.def` are gitignored
   generated artifacts (`.gitignore`, seeded into worktrees by
   `worktree_seed = ["tests/designs/"]`). Same correction the
   sibling probe recorded. This probe keeps the spec's operative
   rules: **hash-pin every input, hard-fail on mismatch, never
   regenerate** (`generate_ref.sh` / `generate_cts_ref.sh` are
   never invoked).
2. **Sha256 oracles now exist.** Unlike the sibling (which could
   only content-check DEFs against oracle JSONs), the committed
   `flow_integration_probe_census.json` `inputs.files[]` records
   the sha256 of every input artifact. This probe resolves its
   expected hashes *from that committed census* — single source
   of truth, no duplicated constants.
3. **"grus-eda `guide`" is the `route --guide-out` subcommand.**
   The grus-eda CLI has no `guide` subcommand; `route
   --tlef --lef --def --guide-out` internally runs its congestion
   route + `build_guides` + `write_guides` and emits a guide file
   consumable by OpenROAD `read_guides` (proven by the
   flow-integration measurement). Flag surface verified in
   `crates/grus-eda/src/main.rs`.
4. **`picorv32.floorplan.def` is pinned but consumed by nothing**
   — no chain runs `place`. It is recorded as
   `provenance_input` for completeness (the spec lists it among
   the committed baseline facts).
5. **sky130 PDK files have no committed hash oracle** (same as
   sibling): presence-checked and stamped `{path, bytes,
   sha256}` — recorded, not oracle-matched.

## Verified starting facts (planning-stage inspection)

- `grus-eda cts` on `picorv32.placed.def` + `picorv32.cts.sdc`
  is the committed `generate_cts_ours.sh picorv32` invocation —
  zero flag overrides, sky130 defaults (`CtsConfig::default()`),
  already measured on this exact placement input
  (`picorv32.cts.ours.report.json`: 230 inserted, depth 4,
  1,597 sinks — context, not this probe's output).
- `grus-eda route --guide-out` on an OpenROAD `write_def`
  legalized DEF is proven — the sibling's chain-ours consumed
  exactly that artifact class. `GCellGrid::build` defaults
  (met1 0.30 / met2–5 0.20) match the adjustments
  `generate_ref.sh` step 5c applies explicitly — guide-vs-guide
  is symmetric.
- `detailed_placement` displacement on the committed
  `picorv32.cts.def`: total 1,704.3 µm / avg 0.2 / max 8.2,
  HPWL 214,110.5 → 215,458.7 µm (+1.0 %) — the reference CTS
  output *does* move under legalization. On grus-eda CTS output
  (sibling chain-ours): **all zeros** — the "legalization-free"
  property this probe re-tests on the reference placement.
- Committed `picorv32.cts.reference.json` is the content oracle
  for `picorv32.cts.def` (10,458 components / 7,008 signal
  nets) and the descriptive CTS reference (253 inserted = 197
  tree + 56 dummy, depth 4, skew −0.034165 ns). Committed
  `picorv32.reference.json` is the oracle for `placed.def` /
  `floorplan.def` (10,205 instances / 6,811 signal nets /
  `placed_hpwl_dbu` 202,260,808).
- Container image `ghcr.io/librelane/librelane:3.0.16`,
  repo at `/work`, PDK at `/pdk/sky130A` (host `$PDK_ROOT`,
  default `~/.ciel`) — identical to the sibling.
  `tests/designs/picorv32/runs/` is gitignored.
- grus-eda `cts` needs `--lib` (timing); `route` does not.
  Neither takes flag overrides here — sky130 defaults are the
  configuration under test.

## Phase flow

`flow_ablation_probe.sh` phases (large outputs under
gitignored `runs/flow-ablation-probe/`):

1. `artifacts` (host) — hash-pin inputs. Oracle-checked
   (sha256 from the committed sibling census): `picorv32.cts.def`,
   `picorv32.placed.def`, `picorv32.cts.sdc`, `picorv32.guide`,
   `picorv32.floorplan.def`. Content-checked: DEF header counts
   vs `picorv32.{reference,cts.reference}.json`. Stamped only:
   3 sky130 PDK files + RCX rules. Committed oracles themselves
   (`flow_integration_probe_census.json`, the two reference
   JSONs, `picorv32.drt.ours.reference.json`) presence-checked.
   **Any sha256 mismatch → verdict `mismatch`, nonzero exit,
   all downstream phases refuse. Missing → `missing`, same
   refusal, with the documented regeneration commands printed.**
2. `chain-refval` (container) — staged byte-copy of
   `picorv32.cts.def` → one openroad process:
   `detailed_placement` (DP_BEGIN/DP_END census +
   `write_def picorv32.legalized.def` + caught
   `check_placement`) → `global_route -verbose
   -allow_congestion -guide_file picorv32.refval.guide
   -congestion_iterations 100` → identical
   `detailed_route -output_drc` / `check_antennas
   -report_file` / `write_def` tail.
3. `chain-guide-iso` (host) — `emit guide-iso`: guarded on
   chain-refval's legalized DEF existing →
   `grus-eda route --tlef --lef --def <refval legalized DEF>
   --guide-out picorv32.guiso.guide`. Records the composition
   link (guide input sha256 == refval legalized sha256).
4. `route-guide-iso` (container) — staged byte-copy of the
   same legalized DEF + `read_guides` the grus guide +
   the identical DRT tail. No DP, no GR — placement state is
   shared with chain-refval by construction.
5. `chain-cts-iso` (host) — `emit cts-iso`: guarded on
   `picorv32.placed.def` → `grus-eda cts --tlef --lef --lib
   --def picorv32.placed.def --sdc picorv32.cts.sdc
   --def-out picorv32.cts.grus.def --report
   picorv32.cts.grus.report.json` (zero overrides). Composition
   link: cts `--def` sha256 == placed.def sha256.
6. `route-cts-iso` (container) — staged byte-copy of the grus
   CTS DEF → one openroad process: same prelude →
   `detailed_placement` (displacement census — spec-required —
   + legalized DEF + `check_placement`) → `global_route` →
   identical DRT tail.
7. `analyze` (container) — all three routed DEFs through one
   identical dual-process Tcl pair per leg (textually identical
   except the DEF path token): placement-estimate surface →
   metrics + caught `check_placement`; then OpenRCX routed
   surface → same metrics + DEF/clock-cell census. Each leg
   independent; missing routed DEF → `skipped.txt` for that
   leg only.
8. `compare`/`census` (host) — degrade-not-fail parsing into
   `compare/comparison.json` and the committed
   `flow_ablation_probe_census.json`, including the drift
   comparison vs the committed sibling census and the
   decomposition arithmetic.

**Explicitly not run** (must appear in `not_run`): production
Rust / `Cargo.*` changes, algorithm or parameter tuning,
modification of any existing harness/census/golden (the
sibling probe and gf180 probes included), reference-artifact
regeneration, re-run of chain-ours (its committed census
numbers are reused with provenance noted), interaction-term
chains (e.g. grus-place + reference-CTS), native grus-eda
detailed routing, hold-time repair, timing-driven steps,
multi-corner, aes/ibex/jpeg, multi-PDK, OpenSTA, PDK data or
large artifacts committed, committed routed/post-CTS DEFs or
SPEFs, input mutation, extra CLI flags, other probes' census
subcommands.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Does chain-refval reproduce the committed chain-ref numbers (wirelength, WNS, TNS, skew) exactly or within noise? | `drift` section — per-metric `{committed, rerun, delta, identical}` over routing scalars, both analysis surfaces, displacement, plus sha256 checks on guide/routed-DEF/DRC/antenna artifacts; every non-identical value is a verbatim finding |
| Q2 | Guide isolation: wirelength, DRC, antenna, WNS/TNS, runtime deltas of chain-guide-iso vs chain-refval? | `routing.{guiso,refval}` records + `comparison.metrics` deltas (`guide_effect`) + `guides.{guiso,refval}` censuses + per-stage runtimes |
| Q3 | CTS isolation: same deltas for chain-cts-iso, plus grus-eda CTS buffer census/depth/spread on the reference placement and the DP displacement census on its output? | `chains.cts_iso.stages.cts` record (parse_report_json + parse_cts_stdout) + `cts_comparison` vs `picorv32.cts.reference.json` + `displacement.cts_iso` vs `displacement.refval` + `comparison.metrics` deltas (`cts_effect`) |
| Q4 | Decomposition: how much of the total gap is guide, CTS, residual (placement + interactions)? | `decomposition` section — `total` (committed ours−ref), `guide_effect`, `cts_effect`, `residual` for wirelength and every analysis metric on both surfaces, with the main-effects-only caveat stated verbatim |
| Q5 | Runtimes of every stage of every chain? | `comparison.runtimes` flat map (stage → seconds, all three chains + analyze legs) + per-stage `runtime_s`/marker-ms in stage records |

## Files

- `tests/designs/picorv32/flow_ablation_probe.sh` —
  committed phase harness (`all|artifacts|chain-refval|
  chain-guide-iso|route-guide-iso|chain-cts-iso|
  route-cts-iso|analyze|compare|comparison|census`;
  `route-guide-iso`/`route-cts-iso` are the container legs,
  documented in `harness.md`)
- `tests/designs/picorv32/emit_flow_ablation_probe.py` —
  stdlib-only emitter/parser: input pinning, host stage
  runners (`cts-iso`, `guide-iso`), comparison + census
  emission incl. drift and decomposition
- `tests/designs/picorv32/flow_ablation_probe_census.json` —
  committed compact census (written by `emit census` after a
  real run)
- `docs/results/<YYYY-MM>.md` — one dated verification entry
  in the established monthly-shard format (failed/divergent
  legs logged with root cause — they are the deliverable)
- `docs/results.md` — one index line under the dated entries
- `docs/benchmarks.md` — per-chain/per-stage runtimes **only
  if actually captured** (they will be — every stage records
  wall time), in the established format
- `tests/designs/README.md` — picorv32 section: the two
  scripts + census, the hash-pin prerequisites, scope
  sentence (only if consistent with sibling entries)
- `kurena/tasks/pico-flow-ablation-probe/design/` — these
  documents
