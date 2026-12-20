# pico-flow-ablation-probe — Harness design

Modelled on `tests/designs/picorv32/flow_integration_probe.sh`
(1,023 lines) + `emit_flow_integration_probe.py` (3,888 lines) —
the sibling probe, not the gf180 original. All large outputs
live under `tests/designs/picorv32/runs/flow-ablation-probe/` —
covered by `.gitignore` (`tests/designs/picorv32/runs/`).

## Files

- `tests/designs/picorv32/flow_ablation_probe.sh` — bash phase
  harness.
- `tests/designs/picorv32/emit_flow_ablation_probe.py` —
  stdlib-only Python emitter/parser (no pip deps, no
  cross-repo imports; same constraint as every committed
  emit_* module).
- `tests/designs/picorv32/flow_ablation_probe_census.json` —
  committed compact census, written by `emit census` after a
  real run.

## Path resolution (emitter)

`HERE = tests/designs/picorv32/` (the directory containing
the emitter — never cwd-dependent). Constants:

```
RUNS        = HERE/runs/flow-ablation-probe/
ART_DIR     = RUNS/artifacts/
RV_DIR      = RUNS/chain-refval/        # staged cts.def, Tcl, captures
GI_DIR      = RUNS/chain-guide-iso/     # host guide stage records
RG_DIR      = RUNS/route-guide-iso/     # staged legalized DEF, Tcl, captures
CI_DIR      = RUNS/chain-cts-iso/       # host cts stage records
RC_DIR      = RUNS/route-cts-iso/       # staged grus CTS DEF, Tcl, captures
AN_DIR      = RUNS/analyze/             # refval/, guide-iso/, cts-iso/ leg dirs
CMP_DIR     = RUNS/compare/
CENSUS      = HERE/flow_ablation_probe_census.json
SIBLING_CENSUS = HERE/flow_integration_probe_census.json  # oracle source
```

Host paths ↔ container paths: repo root mounted at `/work`;
every script-generated path is repo-relative and passes
through one `container_path()` helper. PDK paths inside the
container are `/pdk/sky130A/...` absolutes; on the host
`$PDK_ROOT/sky130A/...` with `PDK_ROOT=${PDK_ROOT:-$HOME/.ciel}`.

## Pinned inputs

Every input is recorded in `artifacts/artifacts.json` with
`{group, path, present, bytes, sha256, expected?, match?}`.

**Sha256 oracle resolution.** Expected hashes are *not*
hardcoded — `emit artifacts` first reads the committed
`flow_integration_probe_census.json` and builds the oracle
map from `inputs.files[]` entries keyed by `key` (basename):

| file | group | oracle sha256 (prefix, from committed census) |
|---|---|---|
| `picorv32.cts.def` | `reference_def` | `59556c0c7a4da5e4…` — consumed by chain-refval |
| `picorv32.placed.def` | `provenance_input`→`cts_input` | `538df08e67d287c8…` — consumed by chain-cts-iso cts |
| `picorv32.cts.sdc` | `committed` | `8cec2422f81224fb…` — consumed by cts + all analyze legs |
| `picorv32.guide` | `committed` | `7c3d09779b8fc58e…` — context census only |
| `picorv32.floorplan.def` | `direct_input` | `4d76a3a115c38350…` — pinned, consumed by nothing |

If the sibling census is missing/unparseable or a needed
`inputs.files` entry or `sha256` field is absent, the
corresponding record gets `match:false` + `oracle_missing`
reason → verdict `mismatch` → **hard failure** (spec:
"hard failure on mismatch" — no silent pass, no fallback
constant).

| group | file | check |
|---|---|---|
| `pdk` | `sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib` | stamped only |
| `pdk` | `sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef` | stamped only |
| `pdk` | `sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef` | stamped only |
| `pdk_stamped` | `sky130A/libs.tech/openlane/rules.openrcx.sky130A.nom.calibre` | stamped only |
| `committed_oracle` | `flow_integration_probe_census.json` | present; sha256 recorded (it is the oracle *source* — self-hash, no expected value) |
| `committed_oracle` | `picorv32.reference.json` | present; content oracle (10,205 instances / 6,811 signal nets / placed_hpwl_dbu 202260808) |
| `committed_oracle` | `picorv32.cts.reference.json` | present; content oracle (10,458 / 7,008 + CTS census) |
| `committed_oracle` | `picorv32.drt.ours.reference.json` | present; `guide.sha256_16` oracle for `picorv32.guide` descriptive check |

Content checks (in addition to sha256): DEF header
component/net tallies vs the oracle JSONs — `cts.def` vs
`picorv32.cts.reference.json` (`def_components` 10458,
`def_signal_nets` 7008), `placed.def`/`floorplan.def` vs
`picorv32.reference.json` (10205 / 6811). Reuse the sibling
emitter's DEF parser — do not write a second one.

Verdicts: `ok` — every required file present and every
oracle-backed check `true`. `missing`/`mismatch` — recorded
verbatim, `emit artifacts` exits nonzero, and every
downstream phase (`chain-refval`, `chain-guide-iso`,
`route-guide-iso`, `chain-cts-iso`, `route-cts-iso`,
`analyze`, `compare`) **refuses** after reading
`artifacts.json`. On `missing` the shell prints the
documented regeneration commands
(`bash tests/designs/picorv32/generate_ref.sh`,
`bash tests/designs/generate_cts_ref.sh picorv32`) —
instructions for the operator only; the probe never runs
them.

## Emit subcommands

`emit_flow_ablation_probe.py` is invoked by the shell; each
writes/updates records under `RUNS/`:

| subcommand | role |
|---|---|
| `artifacts` | resolve oracles from sibling census → pin inputs → `artifacts/artifacts.json`; nonzero exit on `missing`/`mismatch` |
| `cts-iso` | host stage `grus-eda cts` on `picorv32.placed.def` → `chain-cts-iso/cts/cts.json` stage record; guarded on artifacts verdict + placed.def presence |
| `guide-iso` | host stage `grus-eda route --guide-out` on chain-refval's legalized DEF → `chain-guide-iso/guide/route.json`; guarded on refval legalized DEF presence |
| `compare` | read all stage/container captures → `compare/comparison.json` (degrade-not-fail) |
| `census` | assemble committed census → `flow_ablation_probe_census.json` |

`cts-iso`/`guide-iso` split host work from the container
legs for the same reason the sibling split `chain-pre`/
`chain-post`: grus-eda runs on the host, OpenROAD in the
container. Each writes a complete stage record (argv, cwd,
exit, wall ms, parsed metrics, stdout/stderr tails, input/
output stamps); `compare` merges them into
`chains.*.stages`.

## Phases (shell)

Dispatch order and guards:

```
all = artifacts → chain-refval → chain-guide-iso →
      route-guide-iso → chain-cts-iso → route-cts-iso →
      analyze → compare → census
artifacts | chain-refval | chain-guide-iso | route-guide-iso |
chain-cts-iso | route-cts-iso | analyze | compare |
comparison | census        (individual reruns; `comparison`
is a `compare` alias, sibling parity)
```

Ordering rationale: `chain-guide-iso` consumes
chain-refval's legalized DEF, so refval precedes it;
`route-guide-iso` consumes the guide, so it follows
`chain-guide-iso`; `chain-cts-iso`/`route-cts-iso` are
independent of the refval/guide pair but sequenced after
for a deterministic `all`.

Container phases (`chain-refval`, `route-guide-iso`,
`route-cts-iso`, `analyze`) use the gf180/sibling re-exec
pattern: if the container env markers are absent →
`docker run` (or the colima `mise exec docker-cli@latest
colima@latest lima@latest -- docker` fallback on macOS) the
same script with the phase arg and env markers; inside the
container they write Tcl + invoke `openroad` per leg,
capturing `.command`/`.exit`/`.runtime_s`/`.log`/`.tcl`
per process and per-stage `*_BEFORE`/`*_TIME` markers.
Every openroad invocation is failure-shaped: exit code
captured even on nonzero; missing binary/image is a
recorded `container_handoff`/`artifact_acquisition`
blocker, not a crash.

Host phases stage byte-copies with sha256 match checks
before any container leg consumes them (see chains.md for
the per-leg staged names).

## Reused helpers

Two reuse tiers, in preference order:

1. **Sibling emitter import.** `sys.path` already contains
   `HERE`; `import emit_flow_integration_probe as efi`
   gives access to its pure helpers — path helpers
   (`rel_design`-style, already bound to this directory),
   Tcl writers, log/DEF/guide/analysis parsers, marker
   regexes. **Verify purity at implementation**: reject
   anything that reads `RUNS`-relative state at import,
   embeds the sibling's run-dir name or leg names in a
   way that can't be parameterized, or does file I/O at
   module level. Functions that hardcode
   `flow-integration-probe` paths are reimplemented
   locally (~50 lines), never edited in the sibling.
2. **gf180 emit modules** — the sibling's allowed-import
   list carries over verbatim for anything the sibling
   itself imported (`emit_reader_probe`,
   `emit_placement_probe`, `emit_cts_probe`,
   `emit_congestion_probe`, `emit_drt_probe`,
   `emit_cts_quality_probe` — see sibling `harness.md`).
   Same rule: verified pure functions only, never modify.

If an import proves non-pure during implementation, copy
the function body — never edit the source module.

## Container/tool pins

- Image: `ghcr.io/librelane/librelane:3.0.16`.
- Host tool: `cargo build --release -p grus-eda`;
  `GRUS_BIN` fallback `target/release/grus-eda`. Version
  into `environment.grus_eda`.
- OpenROAD version per phase into `openroad.version.txt`.
- Python `sys.version` into `environment.python`.

## Invalidation

Mirror the sibling discipline — every phase deletes its
downstream captures before running:

- `invalidate_all_outputs`: all of `RUNS/` (artifacts are
  re-pinned by `all` anyway).
- `invalidate_artifacts`: `{chain-refval,chain-guide-iso,
  route-guide-iso,chain-cts-iso,route-cts-iso,analyze,
  compare}`.
- `invalidate_chain_refval`: `chain-refval/`,
  `chain-guide-iso/`, `route-guide-iso/`, `analyze/refval/`,
  `compare/` — the legalized DEF feeds guide-iso.
- `invalidate_chain_guide_iso`: `chain-guide-iso/`,
  `route-guide-iso/`, `analyze/guide-iso/`, `compare/`.
- `invalidate_route_guide_iso`: `route-guide-iso/`,
  `analyze/guide-iso/`, `compare/`.
- `invalidate_chain_cts_iso`: `chain-cts-iso/`,
  `route-cts-iso/`, `analyze/cts-iso/`, `compare/`.
- `invalidate_route_cts_iso`: `route-cts-iso/`,
  `analyze/cts-iso/`, `compare/`.
- `invalidate_analyze`: `analyze/`, `compare/`.
- `invalidate_compare`: `compare/` only.
- `invalidate_census`: nothing (emission, not capture).
- Container phases never invalidate `container_reexec.*`
  captures.

Guard ordering: `emit cts-iso` runs only on artifacts
verdict `ok`; `emit guide-iso` runs only if
`chain-refval`'s legalized DEF exists (recorded
`skipped.txt` otherwise — a failed refval DP means no
shared input exists, which is itself the finding);
`route-guide-iso`/`route-cts-iso` run only if their guide/
CTS-DEF inputs exist; `analyze` legs run independently.
A phase that finds upstream incomplete records
`skipped.txt` in its stage dirs and exits 0 — the
completion matrix carries the truth.
