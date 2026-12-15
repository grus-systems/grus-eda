# gf180mcuD scoping census — 2026-12-16

Machine: Apple M4 (macOS 27.2.0 arm64 host), docker route `native`
(`docker` CLI worked directly; the active context is Colima —
`docker info` reports `colima`, Ubuntu 24.04.4 LTS aarch64). Image
`ghcr.io/librelane/librelane:3.0.16` (librelane 3.0.16, ciel 2.4.0,
openroad `dcf36133a369abc8f3c5e5738cd4d82e4903c0e0`, sta 2.7.0,
yosys 0.62 `7326bb7d…`, magic 8.3.623, python 3.13.9). Repo mounted at
`/work`, host `~/.ciel` mounted at `/pdk` (PDK data persists outside
the repo). Full data: `tests/designs/gf180mcu/census.json`; raw run
logs under `tests/designs/gf180mcu/runs/` (gitignored).

## 1. Acquisition (Q1)

- **Path taken: A1** — the LibreLane default Ciel path. A single
  `librelane` invocation performed the fetch and the flow; the A2
  explicit `ciel fetch`/`enable` + `--manual-pdk` fallback was not
  needed (a2-gate: `no a1 succeeded`).
- Exact command (run inside the container, cwd
  `/work/tests/designs/gf180mcu`):

  ```
  librelane config.yaml --run-tag probe --pdk-root /pdk \
      --pdk gf180mcuD --from Yosys.JsonHeader --to OpenROAD.DetailedPlacement
  ```

- open_pdks rev: `54435919abffb937387ec956209f9cf5fd2dfbee` — the
  image's `librelane/pdk_hashes.yaml` pin for `gf180mcu`, and present
  in `ciel ls-remote --pdk-family gf180mcu` (102 hashes listed).
- Log evidence (`runs/probe.librelane.log`):

  ```
  Version 54435919abffb937387ec956209f9cf5fd2dfbee not found locally, attempting to download…
  Downloading common.tar.zst… 100%
  Downloading gf180mcu_fd_io.tar.zst… 100%
  Downloading gf180mcu_fd_ip_sram.tar.zst… 100%
  Downloading gf180mcu_fd_pr.tar.zst… 100%
  Downloading gf180mcu_fd_sc_mcu7t5v0.tar.zst… 100%
  Downloading gf180mcu_fd_sc_mcu9t5v0.tar.zst… 100%
  ```

- Resolved paths: version dir
  `/pdk/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/`,
  variant dir `…/gf180mcuD`. Ciel versions are family-scoped, so the
  fetch materialized all four variants (`gf180mcuA`–`gf180mcuD`)
  under the version dir — ~3.8 GB total on the host
  `~/.ciel/ciel/gf180mcu` (`du -sh`: A 938 MB, B 962 MB, C/D 986 MB
  each; `gf180mcuD` alone ~986 MB). No `/pdk/gf180mcuD` symlink and
  no `ciel/gf180mcu/current` file — the A1 path does not run
  `ciel enable`; the flow resolves the version dir directly.
- Wall time: 60 s for the whole `librelane` invocation (fetch +
  extract + flow). Log timestamps bracket the Classic flow itself at
  18:09:16→18:09:29 UTC (~14 s); the remainder is the Ciel download
  and unpack.
- Failure: none.

## 2. Standard-cell library (Q2)

- PDK config source: `libs.tech/openlane/config.tcl` inside the
  gf180mcuD variant — gf180mcuD ships **no**
  `libs.tech/librelane/config.tcl`, so LibreLane used the openlane
  fallback.
- `default_scl`, verbatim assignment line:

  ```tcl
  set ::env(STD_CELL_LIBRARY) gf180mcu_fd_sc_mcu7t5v0
  ```

- `libs.ref/` contents (fetched libraries): `gf180mcu_fd_io`,
  `gf180mcu_fd_ip_sram`, `gf180mcu_fd_pr`, `gf180mcu_fd_sc_mcu7t5v0`,
  `gf180mcu_fd_sc_mcu9t5v0` — the Ciel `default` include set.
- `gf180mcu_fd_sc_mcu7t5v0` present? **Yes** — `libs.ref/
  gf180mcu_fd_sc_mcu7t5v0/` with `lib/` (15 `.lib` PVT corners),
  `lef/`, `techlef/` (`__nom/__min/__max.tlef`).
- SCL actually used: `gf180mcu_fd_sc_mcu7t5v0` — matches the default.
  Evidence: resolved `config.json` in step `01-yosys-jsonheader`
  (`scl_used_evidence` in census.json) and cell prefixes in the
  synthesized netlists (`cell_prefixes_in_nl_v`:
  `gf180mcu_fd_sc_mcu7t5v0` × 4012 tokens across `*.nl.v`).

## 3. gcd.v synthesis/floorplan (Q3)

- RTL: `tests/designs/gcd/gcd.v` unchanged, sha256 prefix
  `5009f224876d39e5`; SDC `tests/designs/gcd/gcd.sdc` unchanged,
  `7e968b71c0542163`; probe config `config.yaml`, `e8823648014790cf`.
- Flow: the A1 command above; `--from Yosys.JsonHeader --to
  OpenROAD.DetailedPlacement` (same step range as the sky130 gcd
  canonical generation).
- Result: **success** — all 30 step dirs completed
  (`01-yosys-jsonheader` … `30-openroad-detailedplacement`),
  `flow.status = success`, `blocking_step = null`.
- Warnings only, no errors: `[STA-1140] library … already exists`
  (duplicate liberty entries inside each corner `.lib`, line 17) and
  `[RSZ-0020] found 2 floating nets` (VDD/VSS) during
  RepairDesignPostGPL; plus the `PL_TARGET_DENSITY` deprecation
  notice carried over from the gcd config.
- Scale of result: final DEF has 474 stdcell instances, 56 pins,
  `DIEAREA (0 0) (273430 309270)` DBU at 2000 DBU/µm
  (~136.7 × 154.6 µm); `final/metrics.json` reports
  `design__instance__count = 474`. Mid-PnR timing is not signoff:
  setup WNS −5.85 ns at `nom_tt_025C_5v00` is expected this early in
  the flow.
- Runtime: 60 s (fetch + flow, one invocation).

## 4. Artifact census (Q4)

Run outputs live under `tests/designs/gf180mcu/runs/probe/`
(gitignored; regenerate with `probe.sh`). 104 artifacts hashed in
`census.json` (72 `.rpt` flow reports plus the netlist/DEF/SDC set
below). Key rows — `final/` mirrors `30-openroad-detailedplacement/`
(identical hashes):

| path (under `runs/probe/`) | bytes | sha256[:16] |
|---|---|---|
| `02-yosys-synthesis/gcd.nl.v` | 34368 | `6f30e5d40c19f542` |
| `02-yosys-synthesis/gcd.nl.v.json` | 437836 | `10c93ab078c0f75a` |
| `02-yosys-synthesis/synthesis.abc.sdc` | 63 | `a772afa5753e1804` |
| `09-openroad-floorplan/gcd.def` | 40194 | `7b4119cd760a81b8` |
| `09-openroad-floorplan/gcd.nl.v` | 31611 | `8b1bb1d3a272debd` |
| `09-openroad-floorplan/gcd.sdc` | 8458 | `596b3e0d15f4c66f` |
| `21-openroad-ioplacement/gcd.def` | 81496 | `4b8f4cbd5e05e195` |
| `24-openroad-globalplacement/gcd.def` | 81483 | `c1eca300be4968e7` |
| `28-openroad-repairdesignpostgpl/gcd.def` | 90211 | `c583aa53eb87382c` |
| `30-openroad-detailedplacement/gcd.def` | 90211 | `c583aa53eb87382c` |
| `30-openroad-detailedplacement/gcd.nl.v` | 45940 | `05fc2e2c6d4273d4` |
| `30-openroad-detailedplacement/gcd.sdc` | 8503 | `c01130eb564dadc3` |
| `final/def/gcd.def` | 90211 | `c583aa53eb87382c` |
| `final/nl/gcd.nl.v` | 45940 | `05fc2e2c6d4273d4` |
| `final/sdc/gcd.sdc` | 8503 | `c01130eb564dadc3` |

Per-stage `*.nl.v`/`*.sdc` copies exist for steps 09, 12, 14–15,
17, 20–21, 24, 28, 30 (all in `census.json.artifacts`).

PDK files a follow-up reader/STA probe consumes — under
`~/.ciel/ciel/gf180mcu/versions/54435919…/gf180mcuD/` (hashes in
`census.json.pdk.key_files`, 20 files):

- `libs.tech/openlane/config.tcl` — 6034 B, `709b145b2eeccbfe…`
- `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lib/*.lib` — 15 corners,
  ~20 MB each (e.g. `__tt_025C_5v00.lib` 20122761 B,
  `330aa9439255e387…`; `__ff_n40C_5v50.lib` 20416204 B,
  `6e04fbedf4279c89…`; `__ss_125C_4v50.lib` 20001645 B,
  `4c2657ae12581bc1…`)
- `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lef/gf180mcu_fd_sc_mcu7t5v0.lef`
  — 671072 B, `47dadf84c21b20f5…`
- `libs.ref/gf180mcu_fd_sc_mcu7t5v0/techlef/*__{nom,min,max}.tlef`
  — ~33 KB each

Every other file under the variant's `libs.ref/` + `libs.tech/` is
recorded as `{path, bytes}` in `census.json.pdk.file_inventory`
(5259 entries); the open_pdks rev pins their provenance. No PDK file
contents are committed.

Usability note: the formats are exactly what the E0 readers target —
`*.nl.v.json` (Yosys JSON → `yosys_json.rs`), `*.nl.v` (gate-level
Verilog → `verilog.rs`), `*.def` (→ `def.rs`) — and `final/` gives
stable paths. Whether the readers accept gf180mcu cell naming
(`gf180mcu_fd_sc_mcu7t5v0__*`) and PDK-specific attributes is
**untested** — that is the follow-up reader/STA ticket, not this one.

## Not run

Reader/parser outcomes on gf180 artifacts; zero-wire STA comparison;
production-source sky130-assumption inventory; multi-PDK
implementation; any production Rust change; PDK data or large
artifacts committed; gf180mcu/sg13g2/multi-PDK support claims.
