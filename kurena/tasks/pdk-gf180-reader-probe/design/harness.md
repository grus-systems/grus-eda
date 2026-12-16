# Harness — `reader_probe.sh` + `emit_reader_probe.py`

Two committed files under `tests/designs/gf180mcu/`. The shell script
is a thin phase orchestrator (same convention as `probe.sh`); the
Python emitter resolves paths, executes the grus-eda probes, compares
reports, and writes the census.

## Path resolution (emit_reader_probe.py, shared by all phases)

- Design dir: `tests/designs/gf180mcu/` (script-relative, so it works
  from any CWD).
- Run artifacts (host paths):
  - DEF   `runs/probe/final/def/gcd.def`
  - Verilog `runs/probe/final/nl/gcd.nl.v`
  - SDC   `runs/probe/final/sdc/gcd.sdc`
  - Yosys JSON `runs/probe/02-yosys-synthesis/gcd.nl.v.json`
- PDK variant dir: `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  with `PDK_ROOT` defaulting to `~/.ciel` (honor the env var, same as
  `probe.sh`). Inside it:
  - LIB   `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lib/gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib`
  - LEF   `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lef/gf180mcu_fd_sc_mcu7t5v0.lef`
  - TLEF  `libs.ref/gf180mcu_fd_sc_mcu7t5v0/techlef/gf180mcu_fd_sc_mcu7t5v0__nom.tlef`
- Missing variant dir or missing files → the phase records
  `env_unavailable`/`artifact_missing` with the path; it does not
  crash the census. The `artifacts` phase is the only one allowed to
  trigger regeneration (via `probe.sh`).

## `reader_probe.sh` phases

`reader_probe.sh [all|artifacts|probes|ref|census]` (default `all`).

### `artifacts`

1. `python3 emit_reader_probe.py artifacts` — hashes the 7 pinned
   inputs, compares each against the committed `census.json`
   (`artifacts[]` for the 4 run files, `pdk.key_files` for the 3 PDK
   files), writes `runs/reader-probe/artifacts.json`, prints a
   one-word verdict: `reused`, `regenerated`, or `mismatch`.
2. On `regenerated` (any input missing or hash-mismatched): run the
   committed scoping phases — `bash probe.sh env` then
   `bash probe.sh flow` — then re-run step 1. `probe.sh census` is
   **never** invoked: it would rewrite the committed `census.json`
   (timestamps). Each `probe.sh` call self-containerizes exactly like
   the scoping probe.
3. On `mismatch` after regeneration (or `env_unavailable`): record
   and continue — probes measure whatever is actually present; the
   mismatch is data, not a hidden fix.

`artifacts.json` schema: `{decision, files: [{logical_path, bytes,
sha256, expected_sha256, expected_bytes, match}], flow_rerun:
{phases_run, post_regen_all_match}}`. `decision` is `reused` only when
all 7 matched up front; `regenerated` when probe.sh ran; `mismatch`
when post-regen hashes still differ (per-file `match` flags keep the
detail). The printed verdict uses the same three words.

### `probes` (host)

1. `cargo build --release -p grus-eda` once (same pattern as
   `tests/designs/generate_guide_ours_spef.sh`); build time is **not**
   attributed to any probe runtime. The build output/exit are captured
   as `cargo-build.log`/`cargo-build.exit`; a nonzero build makes the
   emitter write `ran:false` probe records rather than measuring a
   stale binary.
2. `python3 emit_reader_probe.py probes` — runs every probe below as
   an independent subprocess with `time.monotonic` wall timing,
   capturing `runs/reader-probe/probes/<name>.stdout.log`,
   `<name>.stderr.log`, and writing `<name>.json`
   `{argv, exit_code, runtime_ms, counts, failed_stage, first_error,
   log_paths}`.
   A nonzero exit never aborts the phase (`set +e` semantics inside
   Python: each probe is `subprocess.run`, result recorded).

   `failed_stage` is best-effort, parsed from stdout stage markers:
   `check-e0` prints `Loading Liberty …` / `Loading LEF …` /
   `Loading Yosys JSON|Verilog|DEF …` per stage, and `congestion`
   prints `Loading technology …` + `Loaded design …`; the last marker
   before the error names the stage that died
   (`liberty`/`lef`/`yosys_json`/`verilog`/`def`/`post_parse`).
   `floorplan` and `sta` print no per-loader markers, so their
   `failed_stage` stays `null` on failure and the census classifies
   from `first_error` text instead (a `check-e0` probe dying inside
   `load_liberty` must not be labeled a netlist failure — this is
   what the field exists for).

`$GRUS` = `target/release/grus-eda`. All paths absolute.

**Tier 1 — `check-e0`, one process per input** (the reader under test
is the last stage reached; earlier stages are shared prerequisites):

| probe | argv (after `$GRUS check-e0`) |
|---|---|
| `liberty` | `--lib $LIB` |
| `lef` | `--lib $LIB --tlef $TLEF --lef $LEF` |
| `yosys_json` | `--lib $LIB --tlef $TLEF --lef $LEF --json $JSON` |
| `verilog` | `--lib $LIB --tlef $TLEF --lef $LEF --verilog $VERILOG` |
| `def` | `--lib $LIB --tlef $TLEF --lef $LEF --def $DEF` |

`check-e0` requires `--lib`, so a Liberty failure would mask the
outcome of every tier-1 design probe — that is what tier 2 covers.

**Tier 2 — lib-free isolation probes** (always run; cheap; they keep
LEF/netlist/DEF outcomes measurable even when Liberty fails):

| probe | argv | exercises |
|---|---|---|
| `lef_def_nolib` | `congestion --tlef $TLEF --lef $LEF --def $DEF` | `load_tech_db` + `parse_def(.., None)`; prints congestion summary on success |
| `json_nolib` | `floorplan --tlef $TLEF --lef $LEF --json $JSON --out runs/reader-probe/probes/floorplan_json.def` | `load_tech_db` + `parse_yosys_json(.., None)` + floorplan emit |
| `verilog_nolib` | `floorplan --tlef $TLEF --lef $LEF --verilog $VERILOG --out runs/reader-probe/probes/floorplan_verilog.def` | `load_tech_db` + `parse_verilog(.., None)` + floorplan emit |

These are the only lib-free CLI consumers of those readers
(`congestion`/`floorplan` pass `lib_db=None`). Their `first_error`
excerpt is authoritative for the failing stage — a floorplan/congestion
error after a successful parse is recorded as such, not as a reader
failure. The two `--out` DEFs are probe byproducts under gitignored
`runs/`.

**STA probes** (zero wire; `--parasitics none` is explicit — the
default is also zero wire, but the flag documents intent). `--lib-hold`
is left unset, so hold checks reuse the same tt Liberty — a recorded
limitation, identical on the OpenSTA side which also loads one
Liberty:

| probe | argv (after `$GRUS sta`) |
|---|---|
| `sta_zero_wire` | `--lib $LIB --tlef $TLEF --lef $LEF --def $DEF --sdc $SDC --parasitics none --json runs/reader-probe/probes/sta_zero_wire.sta.json` |
| `sta_zero_wire_strict` | same + `--strict`, `--json …/sta_zero_wire_strict.sta.json` |

The SDC has no standalone CLI consumer — it is probed through the STA
path (`sta::load_sdc` inside `sta_compute`); the `--json` report's
`skipped.sdc_*` fields carry the SDC diagnostics.

`sta_zero_wire_strict` runs **only when `sta_zero_wire` exits 0** —
a base run that dies in a reader gives the strict run nothing new to
measure. When skipped, its record is `{ran: false, reason:
"base sta failed before reporting"}`. `--strict` still writes its
`--json` before bailing on unclean skips (main.rs writes JSON, then
checks `is_clean`), so a strict nonzero exit is data, not a crash.

**Count extraction** — regexes over each probe's stdout (the tools
print the counts; nothing is re-derived):

- `Loaded Liberty: library=…, cells=N, pins=N, seq_cells=N (ff=N, latch=N), arcs=N`
- `Loaded LEF: dbu/um=N, site=…, routing_layers=N, macros=N, macro_pins=N`
- `Loaded Yosys JSON|Verilog: design=…, cells=N, nets=N, io_pins=N`
- `Loaded DEF: design=…, cells=N, rows=N, tracks=N, nets=N, io_pins=N, hpwl=…`
- `lef: skipped N statements (…)` (stderr skip summary)
- `STA (zero wire): endpoints=N, setup wns=…, tns=…, viol=…, hold …, elapsed=…ms`
- `Floorplan: design=…, cells=N, nets=N, io_pins=N, …`
- `Congestion Estimation: design=…, grid=WxH, …`

`first_error`: on nonzero exit, the first `Error:`/`error` diagnostic
block from stderr+stdout (≤ ~20 lines); on zero exit, `null`.
`stderr_excerpt`: first ~10 lines of stderr whenever it is non-empty
(captures warnings on successful probes too); `null` when stderr is
empty. Always-on diagnostics (LEF skip summary, STA skip summary)
are parsed into `counts`/`skipped` regardless.

### `ref` (container; OpenSTA/OpenROAD zero-wire reference)

Host invocation of `reader_probe.sh ref` self-containerizes with the
exact `probe.sh` docker pattern (same image, `-u`, `/work` + `/pdk`
mounts, `PDK_ROOT=/pdk`, colima/mise fallback) and re-execs
`reader_probe.sh ref` inside; inside the container the phase runs
directly. Inside-container guard: `/.dockerenv` or the nix openroad
path, same test as `probe.sh`. Before the handoff the host deletes the
prior `sta_reference.json`/`openroad.*` captures and records the
container re-exec as `container_reexec.*`; if the handoff itself
fails, it writes a failure-shaped `openroad.exit/log/command` capture
so the census classifies this attempt instead of comparing stale JSON.
When `reader_probe.sh ref` is invoked as part of `all`, a nonzero ref
phase is recorded but does not stop `phase_census`.

Body (container paths):

1. Remove stale `sta_reference.json`/`openroad.*` captures, then
   verify the 4 container-side inputs exist:
   `/pdk/ciel/gf180mcu/versions/<pin>/gf180mcuD/libs.ref/…/{tt lib, cell lef, nom tlef}`,
   `/work/tests/designs/gf180mcu/runs/probe/final/{def/gcd.def, sdc/gcd.sdc}`.
   Missing → write `runs/reader-probe/ref/skipped.txt` with the reason
   and exit 0 (the census records `reference.ran=false`); do not invoke
   openroad on partial inputs.
2. Write `runs/reader-probe/ref/dump_sta_ref.tcl` (heredoc, `<<'EOF'`)
   and `runs/reader-probe/ref/collect_endpoints.tcl` is **inlined** —
   see `reference.md` for the Tcl.
3. Run `openroad -no_init -no_splash /work/tests/designs/gf180mcu/runs/reader-probe/ref/dump_sta_ref.tcl`,
   capturing `openroad.command`, `openroad.exit`, `openroad.runtime_s`,
   `openroad.log` under `runs/reader-probe/ref/` (probe.sh capture
   convention). Record `openroad -version` first line into
   `openroad.version.txt`.
4. The Tcl writes `runs/reader-probe/ref/sta_reference.json`
   (gitignored) — schema in `reference.md`.

### `census`

`python3 emit_reader_probe.py census` — reads `artifacts.json`, all
`probes/*.json` + sta JSONs, `ref/` captures, the committed
`census.json`, and the final DEF (for the cell-name census); writes
the committed `tests/designs/gf180mcu/reader_probe_census.json`.
Missing inputs degrade to `null`/`ran:false` fields — the emitter
never crashes on absent probe output.

### `all`

`artifacts` → `probes` → `ref` → `census`, stopping only on script-level
errors (each phase already tolerates tool failures).

## `probe.sh` reproducibility fixes (the only allowed edits)

Two small harness fixes were needed, each committed separately:

1. Fresh-host PDK root: on a host without `~/.ciel`,
   `docker run -v "$PDK_HOST_ROOT":/pdk` mounts a nonexistent path;
   Docker creates it root-owned and the container's `-u uid:gid` user
   cannot write the Ciel store. `probe.sh` now creates
   `mkdir -p "${PDK_HOST_ROOT}"` on the host side before the
   `docker run` (and `reader_probe.sh`'s ref phase has the same guard).
2. Repeat-env idempotency: LibreLane ships `pdk_hashes.yaml` mode 444,
   so the copy under `runs/census/ciel/` is read-only after the first
   env run. `probe.sh` removes the stale copy before `cp` so a repeated
   `probe.sh env` (used by this ticket's regeneration path) does not
   fail with `EACCES`.

No other `probe.sh` behavior changes.
