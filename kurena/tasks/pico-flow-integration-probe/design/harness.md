# pico-flow-integration-probe — Harness design

Modelled on `tests/designs/gf180mcu/flow_integration_probe.sh`
(902 lines) + `emit_flow_integration_probe.py` (2902 lines).
All large outputs live under
`tests/designs/picorv32/runs/flow-integration-probe/` —
already covered by `.gitignore` (`tests/designs/picorv32/runs/`).

## Files

- `tests/designs/picorv32/flow_integration_probe.sh` —
  bash phase harness.
- `tests/designs/picorv32/emit_flow_integration_probe.py` —
  stdlib-only Python emitter/parser (no pip deps, no
  cross-repo imports; the same constraint as every
  committed emit_* module).
- `tests/designs/picorv32/flow_integration_probe_census.json`
  — committed compact census, written by `emit census`
  after a real run.

## Path resolution (emitter)

`HERE = tests/designs/picorv32/` (the directory containing
the emitter — never cwd-dependent). Design-relative paths
use `rel_design()`-style helpers **reimplemented
locally** (the gf180 modules' helpers are bound to the
gf180mcu directory). Constants:

```
RUNS        = HERE/runs/flow-integration-probe/
ART_DIR     = RUNS/artifacts/
CO_DIR      = RUNS/chain-ours/          # place/, cts/, dp/, route/ stage dirs
RO_DIR      = RUNS/route-ours/
CR_DIR      = RUNS/chain-ref/
AN_DIR      = RUNS/analyze/             # ours/, ref/ leg dirs
CMP_DIR     = RUNS/compare/
CENSUS      = HERE/flow_integration_probe_census.json
```

Host paths ↔ container paths: the container mounts the
repo root at `/work`; every script-generated path is
repo-relative and passes through one `container_path()`
helper (repo-root → `/work/...`) — same pattern as the
gf180 probe. PDK paths inside the container are the
`/pdk/sky130A/...` absolutes below; on the host they are
`$PDK_ROOT/sky130A/...` with `PDK_ROOT=${PDK_ROOT:-$HOME/.ciel}`.

## Pinned inputs

Every input is recorded in `artifacts/artifacts.json`
with `{group, path, present, bytes, sha256, expected?,
match?}`. Groups and oracles:

| group | file | oracle |
|---|---|---|
| `pdk` | `sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib` | stamped only (no committed hash oracle) |
| `pdk` | `sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef` | stamped only |
| `pdk` | `sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef` | stamped only |
| `pdk_stamped` | `sky130A/libs.tech/openlane/rules.openrcx.sky130A.nom.calibre` | stamped only |
| `committed` | `picorv32.cts.sdc` | present + sha256 recorded (git-tracked; docs fixture table gives humans the `8cec2422f81224fb` prefix) |
| `committed` | `picorv32.guide` | sha256_16 == `picorv32.drt.ours.reference.json → guide.sha256_16` (`7c3d09779b8fc58e`) |
| `committed_oracle` | `picorv32.reference.json` | itself read as oracle (instances 10205, signal_nets 6811, placed_hpwl_dbu 202260808) |
| `committed_oracle` | `picorv32.cts.reference.json` | itself read as oracle (def_components 10458, def_signal_nets 7008 + CTS census values) |
| `direct_input` | `picorv32.floorplan.def` | content check: instances/signal_nets vs `picorv32.reference.json` (same netlist as placed.def) |
| `provenance_input` | `picorv32.placed.def` | content check vs `picorv32.reference.json` + getTermBBox HPWL recompute (chain-ours-dp) |
| `reference_def` | `picorv32.cts.def` | content check vs `picorv32.cts.reference.json` (def_components/def_signal_nets) |

Content checks parse the DEF header counts only
(`COMPONENTS`/`NETS` instance+net tallies via a
lightweight counter — the emitter already carries a DEF
parser for routed-DEF metrics; reuse it, do not write a
second one). `match` ∈ `true|false|null` (null = stamped
only). Verdicts:

- `ok` — every required file present and every
  oracle-backed check `true`.
- `missing` / `mismatch` — recorded verbatim; downstream
  phases (`chain-ours`, `route-ours`, `chain-ref`,
  `analyze`, `compare`) **refuse to run** with the
  artifact list. The shell prints the regeneration
  commands (`bash tests/designs/picorv32/generate_ref.sh`,
  `bash tests/designs/generate_cts_ref.sh picorv32`)
  on `missing`.

**Never regenerate.** Unlike the gf180 artifacts phase
(no cascade), this phase only inspects. Kurena
`worktree_seed = ["tests/designs/"]` supplies the
gitignored DEFs on task worktrees; a bare clone fails
loudly, matching every existing picorv32 harness.

## Emit subcommands

`emit_flow_integration_probe.py` is invoked by the
shell; each writes/updates records under `RUNS/`:

| subcommand | role |
|---|---|
| `artifacts` | pin inputs → `artifacts/artifacts.json`; sets verdict |
| `chain-pre` | host stages `place` + `cts` (short-circuit on first incomplete) → `chain-ours/{place,cts}/*.json` stage records + `chains.ours` composition state |
| `chain-post` | host stage `route --guide-out` on the *legalized* DEF, guarded on `chain-ours-dp` completion → `chain-ours/route/*.json` |
| `compare` | read all stage/container captures → `compare/comparison.json` (degrade-not-fail) |
| `census` | assemble committed census → `flow_integration_probe_census.json` |

`chain-pre`/`chain-post` split exists because the
container `detailed_placement` leg sits between CTS and
routing (spec phase order). Each still writes complete
stage records; `compare` merges them into
`chains.ours.stages` keyed by stage name
(`place|cts|detailed_placement|guide`).

## Phases (shell)

Dispatch order and guards:

```
all = artifacts → chain-ours → route-ours → chain-ref →
      analyze → compare → census
artifacts | chain-ours | route-ours | chain-ref |
analyze | compare | comparison | census
                    (individual reruns; `comparison`
                    is a `compare` alias, gf180 parity)
```

`chain-ours` on the host: invalidate → cargo build →
`emit chain-pre` → if CTS completed, `bash "$0"
chain-ours-dp` (container re-exec) → `emit chain-post`.

Container phases (`chain-ours-dp`, `route-ours`,
`chain-ref`, `analyze`) use the gf180 re-exec pattern:
if `RUNS` env markers absent → `docker run` (or the
colima `mise exec docker-cli@latest colima@latest lima@latest
-- docker` fallback on macOS) the same script with the
phase arg and env markers; inside the container they
write Tcl + invoke `openroad` per stage, capturing
`.command`/`.exit`/`.runtime_s`/`.log`/`.tcl` per
process and per-stage `*_BEFORE`/`_TIME` markers.
Every openroad invocation is failure-shaped: exit code
captured even on nonzero; a missing binary/image is a
recorded `container_handoff`/`artifact_acquisition`
blocker, not a crash.

## Reused helpers (imported, never modified)

The emitter does `sys.path.insert(0, <repo>/tests/designs/
gf180mcu)` and imports **only verified path-independent
pure functions** from the committed gf180 emit modules.
Allowed imports (verify each symbol at implementation —
reject anything touching `HERE`/`RUNS`/`DP` constants or
doing file I/O at import):

- `emit_reader_probe`: `iso_now`, `sha256_file`,
  `read_json`, `read_text`, `inum`, `fnum`,
  `nonblank_lines`, `first_error_with_stream`,
  `probe_warnings`, `cap_exit`, `log_tail`.
- `emit_placement_probe`: `parse_place_metrics`
  (place stdout → metrics dict), `tool_version`.
- `emit_cts_probe`: `parse_cts_stdout`,
  `parse_load_phases`, `parse_report_json`,
  `cts_first_error`, `parse_scalars`, `parse_census_file`.
- `emit_congestion_probe`: `parse_congestion_stdout`,
  `parse_guide_file`, `compare_guides`.
- `emit_drt_probe`: `def_metrics`, `via_names_meaning`,
  `resolve_vias`, `signal_nets_in_def`,
  `code_census`, `bucket_excerpts`, `LOG_CODES`,
  `file_stamp`, `DefParseError`.
- `emit_cts_quality_probe`: `RE_ANALYZE_BEFORE`,
  `RE_ANALYZE_TIME` (stage-marker regexes — reused
  verbatim so analyze_a/b timing parses identically).

Anything not on this list is reimplemented locally in the
picorv32 emitter (~the path/stamp helpers are ~50 lines).
If an import proves non-pure during implementation,
copy the function body instead — never edit the gf180
file.

## Container/tool pins

- Image: `ghcr.io/librelane/librelane:3.0.16` (same as
  every committed harness).
- Host tool: `cargo build --release -p grus-eda`;
  `GRUS_BIN=$CARGO_TARGET_DIR/release/grus-eda` fallback
  `target/release/grus-eda`. Version captured via
  `--version` (or build fingerprint) into
  `environment.grus_eda`.
- OpenROAD version captured per phase into
  `openroad.version.txt` (`openroad -version` first
  line), same as gf180.
- Python: `sys.version` into `environment.python`.

## Invalidation

Mirror the gf180 discipline — every phase deletes its
own downstream captures before running, so a partial
rerun can never read stale evidence:

- `invalidate_all_outputs`: all of `RUNS/` except
  `artifacts/`? — no: `all` re-pins too. `RUNS/*`.
- `invalidate_artifacts`: `RUNS/{chain-ours,route-ours,
  chain-ref,analyze,compare}` + census is rewritten at
  the end regardless.
- `invalidate_chain_ours`: `chain-ours/` (place, cts,
  dp, route stage dirs), `route-ours/`, `analyze/ours/`,
  `compare/`.
- `invalidate_chain_ours_dp`: `chain-ours/dp/`,
  `chain-ours/route/`, `route-ours/`, `analyze/ours/`,
  `compare/` — the legalized DEF feeds route.
- `invalidate_route_ours`: `route-ours/`,
  `analyze/ours/`, `compare/`.
- `invalidate_chain_ref`: `chain-ref/`,
  `analyze/ref/`, `compare/`.
- `invalidate_analyze`: `analyze/ours/`,
  `analyze/ref/`, `compare/`.
- `invalidate_compare`: `compare/` only.
- `invalidate_census`: nothing (census is an emission,
  not a capture).
- Container phases never invalidate `container_reexec.*`
  captures (they are written *by* the re-exec bookkeeping
  outside the phase's own outputs).

Guard ordering inside `chain-ours`: `emit chain-pre`
short-circuits place→cts on first failure (a failed
place must not feed cts); the container DP leg runs
only if cts completed; `emit chain-post` runs only if
the legalized DEF exists. A phase that finds its
upstream incomplete records `skipped.txt` in its stage
dirs and exits 0 — the completion matrix carries the
truth.
