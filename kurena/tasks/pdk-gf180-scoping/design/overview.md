# pdk-gf180-scoping — Overview

Measurement-only probe: can this repository's public-tooling path
(`ghcr.io/librelane/librelane:3.0.16` + Ciel + host `~/.ciel` PDK root)
obtain **gf180mcuD** and synthesize/floorplan the already-public
`tests/designs/gcd/gcd.v` RTL — without committing any PDK data and
without touching production Rust?

This is the P0 tooling question of the roadmap's "Portability track —
second public PDK" (`docs/roadmap.md`). It answers *only* the tooling
question. Reader/STA probing, the sky130-assumption inventory, and any
multi-PDK abstraction are follow-up tickets named in the spec's
"Follow-up boundary".

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Can the pinned LibreLane/OpenROAD environment obtain or reference gf180mcuD through the documented public Ciel/LibreLane path? Record versions, paths, hashes, failures. | `census.json` `acquisition`/`tools` blocks + `design/census.md` §1; exact commands in `docs/results/2026-12.md` entry |
| Q2 | Which SCL does the environment select for gf180mcuD by default; is `gf180mcu_fd_sc_mcu7t5v0` available? | `census.json` `pdk.default_scl` / `pdk.scls_present` / `pdk.scl_used`; `design/census.md` §2 |
| Q3 | Can `gcd.v` be synthesized and floorplanned for gf180mcuD without editing the RTL? | `census.json` `flow` block (status, blocking step, error class, runtime); `design/census.md` §3 |
| Q4 | Are the generated Liberty/LEF/DEF/netlist/SDC artifacts usable as follow-up probe inputs? Record paths, sizes, hashes; commit nothing large. | `census.json` `artifacts` + `pdk.key_files` blocks; `design/census.md` §4 |

## What runs vs what does not

**Runs** (all inside the pinned container, host-side wrapper script
`tests/designs/gf180mcu/probe.sh`):

1. Environment census — tool versions/paths, `ciel` state, remote
   version listing vs the pinned open_pdks hash.
2. PDK acquisition — the LibreLane default Ciel path first; explicit
   `ciel fetch`/`enable` fallbacks only if the default path fails
   (each recorded as its own run, never silently swapped).
3. One LibreLane Classic flow on `gcd.v`:
   `--from Yosys.JsonHeader --to OpenROAD.DetailedPlacement` — the same
   step range as the sky130 `gcd` canonical generation, yielding the
   synthesis netlist, floorplan/IO-placement/placed DEFs, and the SDCs
   the flow writes.
4. Artifact census — paths, sizes, SHA-256 of run outputs and of the
   PDK files a follow-up reader/STA probe would consume.

**Explicitly not run** (must be stated in the results entry and
`design/census.md`):

- grus-eda readers or zero-wire STA on the gf180mcu artifacts.
- Any OpenSTA comparison beyond what LibreLane's own flow performs.
- Production-source sky130-assumption inventory.
- Any production Rust change or multi-PDK abstraction.
- Committing PDK data or large generated artifacts.
- Any claim of gf180mcu / sg13g2 / multi-PDK support in `README.md` or
  `docs/status.md`.

## Verified starting facts (planning-stage probe, 2026-12-16)

Read-only container inspection already established — the implementer
re-runs these as part of the census rather than trusting this list:

- Image `ghcr.io/librelane/librelane:3.0.16` is present locally and
  contains: `librelane` 3.0.16, `ciel` 2.4.0, `openroad` (git
  `dcf36133a369abc8f3c5e5738cd4d82e4903c0e0`), `sta` = OpenSTA 2.7.0,
  `yosys` 0.62 (`7326bb7d6641500ecb285c291a54a662cb1e76cf`),
  `magic` 8.3.623.
- The image's `librelane/pdk_hashes.yaml` pins
  `gf180mcu: 54435919abffb937387ec956209f9cf5fd2dfbee` (open_pdks rev).
- `ciel ls-remote --pdk-family gf180mcu` lists 102 prebuilt versions
  including that hash → a prebuilt tarball exists on the Ciel static
  data source (`https://fossi-foundation.github.io/ciel-releases`).
- Host `~/.ciel` currently holds only `sky130A`/`sky130B` at open_pdks
  `8afc8346…` (matches the sky130 pin); no gf180mcu yet.

See `acquisition.md` for the mechanism-level detail (source-verified
in the image) and `probe.md` for the flow/census mechanics.

## Files

- `tests/designs/gf180mcu/probe.sh` — containerized probe driver
  (env census → acquisition → flow → artifact census → `census.json`)
- `tests/designs/gf180mcu/config.yaml` — LibreLane design config for
  `gcd.v` on gf180mcuD
- `tests/designs/gf180mcu/census.json` — committed census output
  (small; paths/sizes/hashes only, no PDK content)
- `tests/designs/README.md` — provenance/license entry for the probe
- `tests/designs/gf180mcu/` run outputs — `runs/` only, gitignored
- `.gitignore` — add the `runs/` pattern
- `kurena/tasks/pdk-gf180-scoping/design/census.md` — required census
  document (answers Q1–Q4)
- `docs/results/2026-12.md` — dated verification entry
- `docs/results.md` — one-line pointer under "Latest dated entries"
- `docs/roadmap.md` — only if the result changes the P0/P1 ordering
