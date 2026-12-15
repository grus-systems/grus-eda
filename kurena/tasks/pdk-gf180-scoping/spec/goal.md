# pdk-gf180-scoping: measurement-only gf180mcuD tooling probe

Determine whether the repository's current public-tooling path can obtain
gf180mcuD and synthesize/floorplan the already-public `gcd` RTL. This is the
first, bounded step toward a second public PDK. It is measurement only: do not
implement production PDK abstraction and do not claim gf180mcu support.

The target is **gf180mcuD** because it is public, Apache-2.0, and on the main
LibreLane/Ciel support path. This ticket answers the tooling question only;
parser/STA probing and the sky130-assumption inventory are follow-up tickets
after the artifact-generation path is known.

## Public anchors

- PDK source/license: <https://github.com/google/gf180mcu-pdk/> is Apache-2.0,
  while the upstream project still describes the open PDK as experimental
  preview/alpha.
- LibreLane PDK documentation
  (<https://librelane.readthedocs.io/en/stable/usage/about_pdks.html>):
  `gf180mcuD` is the default gf180mcu variant; A/B are unsupported and C is
  not the forward-looking shuttle target.
- Ciel (<https://github.com/fossi-foundation/ciel>) supports the `gf180mcu`
  family in Open PDKs layout. The exact revision/hash expected by the pinned
  LibreLane environment must be recorded, not guessed.
- Open PDKs gf180mcu configuration historically defaults `STD_CELL_LIBRARY`
  to `gf180mcu_fd_sc_mcu7t5v0`. Treat that as the initial candidate only; the
  scoping output must record the default SCL actually used by the LibreLane
  version under test.

The repository's pinned reference-tool image is currently
`ghcr.io/librelane/librelane:3.0.16`. Whether that image's LibreLane/Ciel
combination is sufficient for gf180mcuD is itself a P0 question. Do not
silently upgrade the reference image; if a newer image is required, name that
as a follow-up decision.

## Pre-registered questions

1. Can the pinned LibreLane/OpenROAD environment used by this repository
   obtain or reference gf180mcuD through the documented public Ciel /
   LibreLane path? Record exact versions, paths, hashes, and failures. PDK
   data must not be committed.
2. Which standard-cell library does that environment select for gf180mcuD by
   default, and is `gf180mcu_fd_sc_mcu7t5v0` available?
3. Can the already-public `tests/designs/gcd/gcd.v` RTL be synthesized and
   floorplanned for gf180mcuD with LibreLane/OpenROAD without editing the RTL?
   Record the exact configuration, generated artifact names, and the first
   blocking failure if it cannot.
4. Are the generated Liberty, LEF, DEF, netlist, and SDC artifacts small
   enough and public-safe enough to use as inputs to the follow-up reader/STA
   probe? Record paths, sizes, and hashes; do not commit large generated
   artifacts.

## Required outputs

- A committed reproduction script or scripts under `tests/designs/gf180mcu/`
  that document the exact public-PDK acquisition and gcd-generation path.
  Generated PDK data, LibreLane run directories, large netlists/DEF/SPEF, and
  cache artifacts remain gitignored or uncommitted.
- A small amount of committed metadata is allowed when it is under the
  repository golden-size rule and is needed to reproduce the scoping result
  (for example a JSON census of tool paths/versions/hashes), but no PDK file
  contents may be copied into the repository.
- `kurena/tasks/pdk-gf180-scoping/design/census.md` with the answers to the
  four questions, exact commands, versions, and failure classification.
- A dated entry in `docs/results/2026-12.md` (or the current month's shard if
  the ticket lands later) stating exactly what ran, what failed, runtimes, and
  what was not run.
- A short `docs/roadmap.md` update only if the scoping result changes the
  recommended P0/P1 ordering already recorded there.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Running grus-eda readers or zero-wire STA on the generated artifacts.
- Comparing against OpenSTA beyond whatever LibreLane's own flow already does.
- Inventorying sky130-specific assumptions in production source.
- Production Rust changes or multi-PDK abstractions.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or large generated artifacts.
- Do not modify production Rust code to fix blockers; name follow-up tickets
  instead. Small script/test harness fixes are allowed only when needed to
  run the probe itself.
- Do not claim support for gf180mcu, sg13g2, or multi-PDK operation.
- OpenSTA is GPL: use command output only; do not read or copy its source.

## Files

- `tests/designs/gf180mcu/` (new scripts/config/census helpers only)
- `tests/designs/README.md` (provenance/license entry for the gf180mcu probe)
- `kurena/tasks/pdk-gf180-scoping/design/`
- `docs/results/2026-12.md` or the current monthly shard
- `docs/roadmap.md`
- `.gitignore` only if a new generated-artifact pattern needs it

## Verify

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
