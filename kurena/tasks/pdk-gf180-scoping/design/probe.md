# Flow probe — gcd.v on gf180mcuD

## `tests/designs/gf180mcu/config.yaml`

Mirror `tests/designs/gcd/config.yaml`, re-pointing inputs through
`dir::` (the `..` form is proven by `tests/designs/latchscale`):

```yaml
DESIGN_NAME: gcd
VERILOG_FILES: dir::../gcd/gcd.v
CLOCK_PERIOD: 5.0
CLOCK_PORT: clk
PNR_SDC_FILE: dir::../gcd/gcd.sdc
SIGNOFF_SDC_FILE: dir::../gcd/gcd.sdc

FP_CORE_UTIL: 40
PL_TARGET_DENSITY: 0.55
```

- `gcd.v`/`gcd.sdc` are reused **unchanged** — the spec requires "no
  editing of the RTL"; the SDC is design constraints, not PDK data.
  If LibreLane rejects the SDC on gf180mcuD, that is a classified
  finding (`sdc_rejected`), not something to patch silently. A
  probe-local SDC variant may be tried only as a *second recorded
  run*, clearly labeled.
- No `-s/--scl` on the primary run: the PDK config's
  `STD_CELL_LIBRARY` decides, which is what Q2 measures. (`-s` would
  also add the library to Ciel's fetch set — see `acquisition.md` A2
  for the fallback ordering.)
- No PDK-specific keys are added up front; if the flow demands one
  (e.g. a die-area or PDN variable the gf180mcu PDK config does not
  default), the error is the finding — do not invent values without
  recording them as probe decisions in `census.md`.

## `tests/designs/gf180mcu/probe.sh`

Host-side wrapper following `tests/designs/gcd/generate_ref.sh`'s
self-containerizing pattern exactly:

- `SCRIPT_DIR`/`REPO_ROOT` resolution, `CONTAINER_IMAGE` pinned to
  `ghcr.io/librelane/librelane:3.0.16`,
  `PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"`.
- Outside the container (`! -f /.dockerenv` and no nix openroad):
  prefer `docker`, fall back to
  `mise exec docker-cli@latest colima@latest lima@latest -- docker`;
  `docker run --rm -u "$(id -u):$(id -g)" -v "$REPO_ROOT:/work"
  -v "$PDK_HOST_ROOT:/pdk" -e PDK_ROOT=/pdk
  -w /work/tests/designs/gf180mcu <image> bash
  /work/tests/designs/gf180mcu/probe.sh`.
- Inside: phases `env` → `acquire` → `flow` → `census`, each
  `echo`-labeled, wall-time recorded with `date +%s`. `set -euo
  pipefail`, but the `flow` phase must **capture** librelane's exit
  status and continue to `census` — a failed flow is a result, not a
  script failure.

### Phase `env`

Record into `census.json.tools`/`acquisition.pre`:

- `librelane --version`, `ciel --version`, `openroad -version`,
  `sta -version`, `yosys -V`, `command -v` paths for each, magic's
  nix-store path (`command -v magic` + `magic -dnull -version` if it
  works headless, else the path string).
- `ciel ls-pdks`, `ciel path`, `ciel ls --pdk-family gf180mcu`,
  `ciel output` (errors tolerated — record stderr verbatim).
- `ciel ls-remote --pdk-family gf180mcu` → assert the pinned hash
  `54435919abffb937387ec956209f9cf5fd2dfbee` is listed (record the
  count and membership, not all 102 hashes — or record the full list
  in `census.json` if small enough; ~102×41 B ≈ 4 KB, fine).
- Host-side note for the results entry: whether Colima/native docker
  was used, macOS/Linux, and that the PDK root is the host `~/.ciel`
  (mounted), so fetched PDK data persists outside the repo for
  follow-up tickets.

### Phase `acquire` / `flow`

Attempt A1 first (`acquisition.md`): a single `librelane` invocation
performs fetch + flow. Run dir is fixed for census stability:

```
rm -rf runs/probe
librelane config.yaml --run-tag probe --pdk-root /pdk \
    --pdk gf180mcuD --from Yosys.JsonHeader --to OpenROAD.DetailedPlacement
```

(`rm -rf runs/probe` deletes only the probe's own run dir — same
convention as `generate_ref.sh`'s `rm -rf "$RUN_DIR"`.)

- Tee the full librelane output to `runs/probe/librelane.log`
  (gitignored with the rest of `runs/`).
- On nonzero exit: classify per the taxonomy below from the log +
  which step dirs exist under `runs/probe/`; then, only if the
  failure is fetch/config-resolution, try A2 as a **second recorded
  run** (`--run-tag probe-a2`, log `librelane-a2.log`). Do not loop
  further; A3 is a documented decision, not an automatic retry.
- On success or classified failure: proceed to `census`.

### Phase `census`

Emit `tests/designs/gf180mcu/census.json` (committed; keep it small —
paths/sizes/hashes, no file contents). Required blocks:

- `meta`: date, host OS/arch, docker route (native/colima), image,
  worktree path note.
- `tools`: version string + `command -v` path per tool.
- `acquisition`: branch run (A1/A2/A3), commands, wall times,
  `ls-remote` membership, resolved PDK paths
  (`/pdk/ciel/gf180mcu/versions/<hash>/gf180mcuD` + any
  `/pdk/gf180mcuD` symlink), `ciel ls`/`output` state.
- `pdk`: `open_pdks_rev` (must equal `54435919…`; mismatch = finding),
  `default_scl` (verbatim `STD_CELL_LIBRARY` from the PDK's
  `libs.tech/librelane/config.tcl` — or from `libs.tech/openlane/
  config.tcl` when LibreLane uses that fallback; record which file
  supplied it), `scls_present` (`ls libs.ref/`),
  `scl_used` (cell prefix in `*.nl.v` + resolved-config evidence),
  `key_files` (see below).
- `flow`: config used, exact command, `status`
  (`success`/`fetch_failed`/`pdk_config_missing`/`scl_missing`/
  `synth_failed`/`sdc_rejected`/`floorplan_failed`/
  `mid_pnr_step_failed`/`placement_failed`/`env_unavailable`/`other`),
  `blocking_step` (last completed + first failed step dir names),
  `error_excerpt` (tail of the failing step's log, ≤ ~60 lines),
  `runtime_s`.
- `artifacts`: every file under `runs/probe*/` matching the probe
  outputs — `*.nl.v`, `*.nl.v.json`, `*.def`, `*.sdc`, plus the
  flow's own reports — each `{path, bytes, sha256}`.
- `pdk.key_files`: sha256 + bytes for the files a follow-up
  reader/STA probe consumes: both `config.tcl`s, every file under the
  used SCL's `liberty/` `lef/` `techlef/` dirs (typically ≤ ~20
  files), and the PDK-level `lef/`/`techlef/` if present. For every
  other file under `libs.ref/` + `libs.tech/` record
  `{path, bytes}` only — GDS/mag views are large; the open_pdks rev
  pins their provenance.
- `not_run`: the explicit list from `overview.md`.

JSON emission: `python3` inside the container (present —
`generate_ref.sh` already relies on it) or a small heredoc; no new
dependencies. SHA-256 via `sha256sum`/`shasum -a 256` (check which
the image has; `shasum` fallback).

## Failure classification taxonomy

Assign exactly one `flow.status`; keep the failing step's log tail in
`error_excerpt` and quote the decisive line in `census.md`/results:

| status | meaning |
|---|---|
| `success` | flow reached `OpenROAD.DetailedPlacement`; artifacts enumerated |
| `fetch_failed` | Ciel/LibreLane could not obtain the pinned build (network, tarball, token) |
| `pdk_config_missing` | version dir exists but `libs.tech/librelane/config.tcl` (or `openlane/` fallback) absent |
| `scl_missing` | PDK config resolved but the SCL's `config.tcl`/liberty/lef absent (incl. the default-set-doesn't-include-SCL case) |
| `synth_failed` | `Yosys.Synthesis` errored on `gcd.v` |
| `sdc_rejected` | `OpenROAD.CheckSDCFiles`/`STAPrePNR` rejected the reused `gcd.sdc` |
| `floorplan_failed` | `OpenROAD.Floorplan` (or `DumpRCValues`) errored |
| `mid_pnr_step_failed` | a step between Floorplan and GlobalPlacement errored (name it: `TapEndcapInsertion`, `GeneratePDN`, `IOPlacement`, …) |
| `placement_failed` | `GlobalPlacement`/`DetailedPlacement` errored |
| `env_unavailable` | docker/colima or the image itself could not run — no container phase executed; census records what little was measurable on the host |
| `other` | anything else — `error_excerpt` must name it |

Step dirs under `runs/probe/` (or `runs/probe-a2/` for the fallback
run) are numbered (`02-yosys-synthesis`, `21-openroad-ioplacement`,
…); map the last-present dir + log tail to the status. Do not guess —
quote the log.

## SCL-used evidence (Q2 detail)

Three signals, all recorded:

1. `default_scl`: `STD_CELL_LIBRARY` assignment in
   `libs.tech/librelane/config.tcl` (grep the `set ::env(...)` /
   `set_env` line verbatim).
2. `scls_present`: `ls <variant>/libs.ref/` — is
   `gf180mcu_fd_sc_mcu7t5v0` among the fetched libraries?
3. `scl_used`: cell-name prefixes in `runs/probe/*/02-yosys-synthesis/*.nl.v`
   (e.g. `gf180mcu_fd_sc_mcu7t5v0__*` vs `gf180mcu_fd_sc_mcu9t5v0__*`)
   and/or the resolved `STD_CELL_LIBRARY` in the run's resolved
   config/log. If synthesis never ran, `scl_used = null` with the
   reason.

## Not run — restated for the implementer

No grus-eda reader/STA invocation on gf180 artifacts; no OpenSTA
comparison beyond LibreLane's internal steps; no production Rust
diff; no PDK content in git; no support claims in README/status.
