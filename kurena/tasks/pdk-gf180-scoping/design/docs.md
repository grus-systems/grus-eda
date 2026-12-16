# Documentation updates

## `tests/designs/README.md`

Add a new `### gf180mcuD probe` subsection at the end of Section 1
(Design Catalog & Provenance), after `repro_extreme_ceff`. Required
content per the acceptance criterion "provenance rule":

- **Directory**: `tests/designs/gf180mcu/` — tooling probe, not a
  benchmark design; no golden reference metrics.
- **Origin/license**: PDK is Google/GlobalFoundries gf180mcu,
  Apache-2.0 (`github.com/google/gf180mcu-pdk`), built into Open
  PDKs layout by fossi-foundation/open_pdks at revision
  `54435919abffb937387ec956209f9cf5fd2dfbee` and distributed as a
  prebuilt Ciel archive; fetched by Ciel 2.4.0 / LibreLane 3.0.16
  inside `ghcr.io/librelane/librelane:3.0.16`. RTL input is
  `tests/designs/gcd/gcd.v` (BSD 3-Clause, ORFS — see the `gcd`
  entry), reused unmodified.
- **Acquisition path**: PDK root = host `~/.ciel` (mounted `/pdk` in
  the container); LibreLane's default `--ciel-pdk` path fetches the
  pinned open_pdks rev; explicit `ciel fetch`/`enable` is the
  documented fallback. **No PDK data is committed** — it lives under
  `~/.ciel/ciel/gf180mcu/versions/<hash>/` outside the repo.
- **Committed**: `probe.sh`, `config.yaml`, `census.json` (paths,
  sizes, SHA-256 of toolchain/PDK/run artifacts — metadata only).
- **Gitignored**: `runs/` (LibreLane run dirs, logs, generated
  DEF/netlist/SDC — regenerate with `probe.sh`).
- **Scope statement**: measurement only. Records whether the public
  tooling path can obtain gf180mcuD and run gcd through synthesis +
  floorplan/placement; it does **not** claim gf180mcu, sg13g2, or
  multi-PDK support anywhere.

Keep the entry proportional — a short paragraph block like the
`sta_edge`/`sta_clocks` fixture entries, not a table.

## `docs/results/2026-12.md`

Append at the end of the shard (entries are chronological; newest
dated entries may already exist for 2026-12-16 — place accordingly):

```
### 2026-12-XX — pdk-gf180-scoping: gf180mcuD acquisition + gcd
synthesis/floorplan probe (measurement-only)
```

Body must state, per the acceptance list:

- Machine + docker route; image tag; tool versions measured
  (librelane/ciel/openroad/sta/yosys/magic).
- The exact acquisition commands run and which branch (A1/A2/A3)
  produced the PDK; open_pdks rev + `ciel ls-remote` membership;
  resolved filesystem paths.
- Default SCL recorded from the PDK config + whether
  `gf180mcu_fd_sc_mcu7t5v0` was fetched/used.
- The flow command, `flow.status`, blocking step + quoted error if
  failed, wall-clock runtimes (fetch and flow separately — honest
  measurement, cache state noted).
- Artifact table pointer (`census.json`) — paths/sizes/hashes, and
  the explicit statement that generated artifacts are gitignored and
  PDK data is not committed.
- **What was not run**: reader/parser outcomes, zero-wire STA
  comparison, production-source inventory, multi-PDK implementation —
  verbatim-ish, matching the spec's follow-up boundary.

## `docs/results.md` (index)

Add one line under "Latest dated entries" pointing at the shard
entry, matching existing style:

```
- 2026-12-XX — pdk-gf180-scoping: gf180mcuD tooling probe —
  <one-line verdict> (measurement-only)
  ([`results/2026-12.md`](results/2026-12.md))
```

## `docs/roadmap.md`

Conditional only. The portability track's P0 item is "prove the
tooling path". Touch this file **only** if the measured result
changes the recommended P0/P1 ordering — examples that qualify:

- gf180mcuD unobtainable via the pinned image → the track's first-PDK
  choice or the "do not silently upgrade the image" constraint needs
  revisiting (name the newer-image evaluation as a prerequisite).
- A different second-PDK candidate becomes preferable on evidence.

A successful probe that confirms the recorded ordering → **no edit**.
If edited, keep it to the portability-track section and mirror the
existing prose style; do not add support claims.

## `.gitignore`

Add exactly:

```
tests/designs/gf180mcu/runs/
```

near the other per-design `runs/` entries. Nothing else —
`census.json` and the scripts must remain tracked. Verify with
`git check-ignore tests/designs/gf180mcu/census.json` (must NOT be
ignored) and `git check-ignore tests/designs/gf180mcu/runs/x` (must
be ignored).

## Version / claims policy

- No `[workspace.package]` bump — no functional change.
- No edits to `README.md` or `docs/status.md` claiming gf180mcu or
  multi-PDK support; `docs/status.md`'s "supported implementation
  PDK is sky130_fd_sc_hd" statement stays true.
- OpenSTA is GPL: the probe uses `sta` only inside LibreLane's own
  flow and `sta -version` output; no source reading/copying.
