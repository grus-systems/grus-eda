# jpeg-guide-accuracy-probe — Overview

Measurement-only probe: does the guide-stage STA estimate predict
the final routed-outcome STA surface, and does grus-eda's guide
predict its own routed result better or worse than OpenROAD's guide
predicts its own? The E4.1 criterion scores guide quality by box
overlap with OpenROAD's guide (>= 0.70). The jpeg flow probe
measured that overlap at **0.032** while both chains completed
detailed routing with DRC 0 and wirelength parity — overlap
provably fails to predict routing outcome at 61k cells. This probe
replaces the proxy with the decision-relevant quantity: per-endpoint
arrival/slack error of each guide-stage estimate against the same
chain's routed STA, measured on one identical OpenROAD analysis
surface in the pinned container.

**Measurement only: no production changes, no router/topology
changes, no re-running of detailed routing when hash-verified
artifacts survive.**

## The measured surfaces

For each design, two chains × two parasitic stages = four STA
surfaces, all scored by the *same* generated Tcl in the pinned
container (`ghcr.io/librelane/librelane:3.0.16`; OpenROAD
`dcf36133…` per the source censuses; the grus-eda version is
recorded fresh per run — the workspace has moved past the
0.18.26 the source probes ran):

| design.chain | guide-stage DEF (pre-route) | guide parasitics | routed DEF | routed parasitics |
|---|---|---|---|---|
| `jpeg.ours` | `chain-ours/dp/jpeg.cts.legalized.def` | grus `route --guide-out` guide → `grus-eda sta --parasitics guide --spef-out` → OpenROAD `read_spef` | `route-ours/jpeg.drt.ours.def` | OpenRCX `extract_parasitics` + SPEF round-trip |
| `jpeg.ref` | `chain-ref/jpeg.cts.legalized.def` | OpenROAD `global_route -guide_file` guide → `read_guides` + `estimate_parasitics -global_routing` | `chain-ref/jpeg.drt.ref.def` | same |
| `picorv32.refval` | `chain-refval/picorv32.legalized.def` (shared) | OpenROAD guide → `read_guides` + `estimate_parasitics -global_routing` | `chain-refval/picorv32.drt.refval.def` | same |
| `picorv32.guide_iso` | same shared legalized DEF | grus `route --guide-out` guide → `grus-eda sta --spef-out` → `read_spef` | `route-guide-iso/picorv32.drt.guiso.def` | same |

"Guide-stage" means the STA OpenROAD computes on guide-derived
parasitics applied to the **pre-route legalized DEF** — the same
netlist/placement/CTS state the router actually started from. The
guide surface and the routed surface of one chain therefore differ
in exactly two ways: parasitic model (guide estimate vs extracted
routes) and DEF state (pre-route vs post-route, which adds routing
obstacles/vias but no instances). That is the quantity the spec
asks for: "guide-stage STA estimate … to the same chain's final
routed STA".

Chain naming follows the source probes verbatim: jpeg legs are
`ours`/`ref` (flow-probe names); picorv32 legs are `refval`/
`guide_iso` (ablation names — see below). `guide_engine` per chain:
`ours`/`guide_iso` = grus-eda (`route --guide-out` + `sta
--parasitics guide`), `ref`/`refval` = OpenROAD (`global_route
-guide_file` + `estimate_parasitics -global_routing`).

## Design selection

- **jpeg (primary)** — `tests/designs/jpeg/flow_probe_census.json`:
  both chains routed end-to-end, DRC 0, routed STA surfaces already
  captured by the flow probe's analyze legs. Guide overlap
  ours-vs-ref = **0.032** (`guides.comparison.ours_vs_ref.
  box_weighted_overlap`) — the regime where the proxy is known to
  fail.
- **picorv32 (control)** — `tests/designs/picorv32/
  flow_ablation_probe_census.json`: the ablation's `refval` vs
  `guide_iso` pair, NOT the older flow-integration `ours`/`ref`
  pair. Reasons: (a) spec asks for "picorv32 where overlap is
  high" — `refval_vs_guide_iso.box_weighted_overlap` = **0.960**;
  (b) the two chains share the *byte-identical* legalized DEF
  (guide isolation by construction — the ablation's whole point),
  so the guide-stage DEF is literally the same file for both
  picorv32 guide surfaces; (c) routed DEFs for both legs exist
  with census-recorded sha256. The flow-integration pair was
  rejected: its overlap is only 0.19 (per its census) and its
  chains differ in placement *and* CTS, confounding the control.

## Verified starting facts (planning-stage inspection)

- **All upstream artifacts survive** on this host, in sibling
  worktrees (worktrees share one filesystem):
  - jpeg: `.kurena/wt/jpeg-flow-probe/tests/designs/jpeg/
    runs/flow-probe/` — both routed DEFs
    (`route-ours/jpeg.drt.ours.def` 37.8 MB sha `d0d7b0dd…`,
    `chain-ref/jpeg.drt.ref.def` 43.9 MB sha `eb797f20…`), both
    legalized DEFs, both probe guides, derived `jpeg.cts.sdc`.
    Every sha256 re-verified against `flow_probe_census.json` at
    planning.
  - picorv32: `.kurena/wt/pico-flow-ablation-probe/tests/designs/
    picorv32/runs/flow-ablation-probe/` — shared legalized DEF,
    `picorv32.refval.guide`, `picorv32.guiso.guide`, both routed
    DEFs. Every sha256 re-verified against
    `flow_ablation_probe_census.json` at planning.
  - The probe therefore **never re-runs placement/CTS/global
    route/detailed route** (~38 min/chain DRT avoided). The
    `artifacts` phase still implements the spec's survival check:
    resolve candidate roots → sha256-verify against the committed
    census → copy verified files into this probe's scratch →
    `missing`/`mismatch` verdict refuses downstream phases. See
    `upstream.md`.
- **grus guide-SPEF path exists and is CLI-verified**:
  `grus-eda sta --lib --tlef --lef --def --sdc --parasitics guide
  --guide <p> --spef-out <p>` (`crates/grus-eda/src/main.rs`
  `StaArgs`). `set_propagated_clock` in SDC is supported
  (`sta/sdc.rs`). The jpeg/picorv32 grus guides are OpenROAD
  `global_route -guide_file` format — the same format
  `read_guides`/`estimate_parasitics -global_routing` consumes
  (proven by both source probes).
- **Endpoint-dump mechanism exists**: `generate_ref.sh` step 9 /
  picorv32 step 9c `collect_endpoints_json` —
  `find_timing_paths -path_delay max|min -endpoint_path_count 1
  -group_path_count 100000`, `sta::time_sta_ui` for
  arrival/required/slack. Ordering constraint recorded there:
  **max paths must be collected before min paths** — calling
  `-min` first invalidates the `-max` PathEnds and segfaults
  OpenROAD 2026-02-17. Endpoints with no min-corner path emit
  null and are counted.
- **One parasitic surface per openroad process** — the flow
  probe's dual-process split exists because evaluating STA under
  placement-estimate parasitics *and then* OpenRCX
  `extract_parasitics` in one process segfaults OpenSTA
  (`sta::ClkSkew::srcLatency` stale timing-graph state,
  bisected). This probe needs no such split: each of the 8
  surfaces is a single clean process, and guide-vs-routed
  comparison happens in Python, never in one Tcl process.
- **`estimate_parasitics` is propagation-state sensitive**
  (jpeg-cts-probe measured 2026-12-21): it must run after
  `set_propagated_clock` or it under-annotates clock-tree nets.
  All four SDCs here are already-propagated (`jpeg.cts.sdc`
  derived = `jpeg.sdc` + `set_propagated_clock [get_clocks
  core_clk]` — byte-exact recipe re-verified, 277 B sha
  `adb13738…`; `picorv32.cts.sdc` committed with the same line).
  The surface Tcl still issues an explicit
  `set_propagated_clock` at the end of `read_inputs`, before any
  parasitic estimation — idempotent, uniform across the three
  parasitic modes (see `surfaces.md`).
- **Committed inputs present in this worktree**: `jpeg.sdc`
  (sha `7e968b71…`), `jpeg.guide` (committed_reference —
  *not* consumed by any surface; the surfaces use the two probe
  guides), `jpeg.reference.json`/`jpeg.sta.reference.json`
  (oracles, presence-checked), `picorv32.cts.sdc` (sha
  `8cec2422…` vs ablation census `inputs.files`), both source
  census JSONs (oracle sources), 4 sky130 PDK files (stamped).
- `tests/designs/jpeg/runs/` and `tests/designs/picorv32/runs/`
  are gitignored → all probe products land under
  `tests/designs/jpeg/runs/guide-accuracy-probe/` (the probe is
  jpeg-namespaced per spec `## Files`; picorv32 inputs are read
  from `tests/designs/picorv32/` and staged copies live inside
  the jpeg run tree).
- DRT runtimes that made reuse mandatory: route-ours ≈ 2282 s,
  chain-ref DRT tail ≈ comparable; full routed DEFs 37–44 MB.

## Phase flow

`guide_accuracy_probe.sh` phases (all large outputs under
gitignored `runs/guide-accuracy-probe/`):

1. `artifacts` (host) — pin committed inputs; resolve upstream
   roots; copy + sha256-verify the 11 upstream artifacts;
   regenerate + hash-check `derived/jpeg.cts.sdc`. Verdict
   `ok|missing|mismatch` gates everything.
2. `guide-spef` (host) — `cargo build --release -p grus-eda`
   (no timeout), then per grus-guide chain
   `grus-eda sta … --parasitics guide --guide … --spef-out …`.
   Produces `spef/jpeg.ours.guide.spef` and
   `spef/picorv32.guide_iso.guide.spef`. Records argv/exit/
   runtime/spef sha256 — the spec's "re-run stage records its
   runtime and hash provenance".
3. `surfaces` (container re-exec) — generate 8 surface Tcls,
   run 8 clean `openroad` processes sequentially (jpeg legs
   first), each producing `analysis_scalars.tcl` +
   `endpoints.tsv` + per-mode SPEF provenance.
4. `compare`/`comparison` (host) — parse all captures into
   `compare/comparison.json` (degrade-never-fail).
5. `census` (host) — project into committed
   `guide_accuracy_probe_census.json`.

`all` runs 1→5 in order; each phase is independently re-runnable
and capture-invalidating (harness.md).

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Per chain, guide-stage vs routed STA error (endpoint arrival/slack distribution, WNS/TNS)? | `comparison.designs.<d>.chains.<c>.guide_vs_routed` — paired endpoint error distributions (signed + absolute, median/p90/worst) on arrival+slack × setup+hold corners, WNS/TNS deltas |
| Q2 | Which engine's guide predicts its OWN routed outcome better? | The two `guide_vs_routed` distributions per design grouped by `guide_engine` (`grus` vs `openroad`); `cross_design` per-chain error summaries |
| Q3 | Cross-prediction: does either guide predict the OTHER chain's routed outcome better? | `cross_prediction` 2×2 matrix per design (guide chain × routed chain), same error stats |
| Q4 | Does guide-to-routed error scale with guide-overlap divergence? | Per-design error summaries recorded next to the source censuses' overlap values (`guides.comparison.*.box_weighted_overlap` — quoted, not recomputed); interpretation in the results shard |
| Q5 | Control: picorv32 (overlap 0.96) — does accuracy track overlap? | Identical schema on `picorv32.{refval,guide_iso}`; `cross_design` summary block |

## Explicitly not run

- No production changes (`crates/`, `Cargo.*` untouched); no
  changes to any existing probe harness, census, golden, or
  committed Tcl.
- No re-run of placement, CTS, global route, detailed placement,
  or detailed routing — upstream artifacts are consumed
  hash-verified; a `missing`/`mismatch` verdict blocks rather
  than regenerates (regeneration commands are printed as
  evidence, never executed).
- No multi-corner, no hold-repair, no timing exceptions, no
  min-period/DRV surfaces, no OpenSTA binary runs (OpenROAD's
  embedded OpenSTA is the analysis engine throughout), no
  grus-eda routed-DEF STA (`sta --spef` on routed SPEFs is not
  needed — OpenROAD is the common analysis surface by spec).
- No new committed Tcl: surface Tcls are generated per leg into
  `runs/` (gitignored) exactly like `flow_probe.sh
  write_analysis_tcls`; the spec's "any committed Tcl the
  analysis requires" resolves to none.
- The committed `jpeg.guide`/`picorv32.guide` (pre-CTS
  `committed_reference` guides) are not inputs — every surface
  uses the post-CTS probe guides.
- OpenROAD readback of the grus guides (`read_guides` +
  `estimate_parasitics -global_routing` applied to the grus
  guide files — the picorv32 `guide_ours_readback` mode) is not
  measured: the spec names exactly two guide paths (grus SPEF
  for ours-side chains, `-global_routing` for ref-side), and a
  third variant would isolate RC-model vs topology effects —
  a legitimate follow-up, out of scope here.
- Other probes' census subcommands, other designs (aes/ibex/
  gcd/gf180), PDK data or large artifacts committed.

## Files

- `tests/designs/jpeg/guide_accuracy_probe.sh` — committed
  phase harness (`all|artifacts|guide-spef|surfaces|
  compare|comparison|census`)
- `tests/designs/jpeg/emit_guide_accuracy_probe.py` —
  stdlib-only emitter/parser: input pinning, upstream
  resolution/copy/verify, guide-SPEF host runner, surface
  capture parsers, comparison + census emission
- `tests/designs/jpeg/guide_accuracy_probe_census.json` —
  committed compact census (written by `emit census` after a
  real run)
- `docs/results/<YYYY-MM>.md` — one dated verification entry in
  the established monthly-shard format
- `docs/results.md` — one index line under the dated entries
- `tests/designs/README.md` — jpeg section entry for the two new
  scripts + census, consistent with sibling entries
- `kurena/tasks/jpeg-guide-accuracy-probe/design/` — these
  documents
