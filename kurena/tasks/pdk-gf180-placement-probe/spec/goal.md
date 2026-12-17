# pdk-gf180-placement-probe: measurement-only gf180mcuD placement probe

Measure how far the current `grus-eda place` pipeline gets on the public
gf180mcuD gcd floorplan artifacts whose generation was measured in
`pdk-gf180-scoping`. This is the next bounded step after the reader/zero-wire
STA probe, the gf180mcuD min-period recheck, and the sky130 assumption
inventory. It is measurement only: do not implement production PDK
abstraction, do not patch production Rust to make the probe pass, and do not
claim gf180mcu or multi-PDK support.

Public baseline facts:

- The pinned scoping flow completes `Yosys.JsonHeader` through
  `OpenROAD.DetailedPlacement` for gf180mcuD gcd in the pinned LibreLane
  container. The committed scoping census includes
  `runs/probe/21-openroad-ioplacement/gcd.def` (81,496 bytes, sha256
  `4b8f4cbd5e05e195032ef2b031bc8f8118dd79dc835e2a262d85a06554755c52`).
- `tests/designs/gf180mcu/config.yaml` uses `FP_CORE_UTIL: 40` and
  `PL_TARGET_DENSITY: 0.55`.
- The reader probe established that the current LEF/DEF readers parse the
  final placed gf180mcuD artifacts and that zero-wire STA matches the pinned
  reference on ordinary endpoints. That does **not** measure placement:
  placement consumes a floorplan DEF with unplaced logic rows and depends on
  site/row geometry and physical-cell classification.
- The sky130 E2 criterion in `docs/e2-placement.md` is OpenROAD
  `check_placement` reporting zero violations, OpenROAD `detailed_placement`
  accepting the output, and legalized HPWL within 5% of OpenROAD. Use that as
  a measuring stick only; this probe must not convert it into a support claim.
- The committed sky130 reference method is `tests/designs/gcd/generate_ref.sh`
  steps 3-4: derive a canonical floorplan DEF from the post-IO-placement DEF
  by marking `CORE` instances `UNPLACED`, then run OpenROAD
  `global_placement -density 0.55` plus `detailed_placement` on that same
  canonical input.

## Pre-registered questions

1. Can the pinned post-IO-placement gf180mcuD DEF be canonicalized into a
   floorplan input by the same committed transformation used for sky130, and
   what are its instance/type/status, row, track, net, and site/DBU counts?
2. Does `grus-eda place --target-density 0.55` load that canonical input and
   complete global placement, legalization, and DEF writing? Record exit
   code, runtime, iteration count, convergence, initial/final overflow when
   available, HPWL values, displacement, warnings, and first error.
3. Does OpenROAD `check_placement -verbose` report zero violations for the
   grus-eda output DEF? Does a separate OpenROAD `detailed_placement` run
   accept it without moving it (total/average/max displacement and delta
   HPWL)? Treat nonzero movement or violations as measured findings, not as
   something to fix in this ticket.
4. How does the legalized HPWL of the grus-eda output compare with OpenROAD
   `global_placement -density 0.55` + `detailed_placement` on the exact same
   canonical DEF, when both HPWL values are recomputed by the same OpenROAD
   `getTermBBox` script? Record signed DBU and percentage gaps and whether
   the absolute gap is within the existing 5% measuring stick.
5. Does the HPWL printed by `grus-eda place` agree with the independent
   OpenROAD `getTermBBox` recomputation on the grus-eda output DEF? Record
   the exact integer DBU difference; do not hide a small systematic
   difference.
6. What is the first blocking compatibility class, if any: environment or
   artifact acquisition, canonicalization, reference generation, grus-eda
   load/parse, global placement, legalization, DEF write, OpenROAD legality
   validation, comparison impossibility, or none?

## Required probe shape

- Add a committed `tests/designs/gf180mcu/placement_probe.sh` phase harness
  and `tests/designs/gf180mcu/emit_placement_probe.py` emitter. It may reuse
  or import small helpers from the committed reader-probe harness, but do not
  weaken or rewrite the existing reader/zero-wire/min-period probe behavior.
- Inputs must be pinned against the committed scoping census before use:
  the tt Liberty, cell LEF, tech LEF, final SDC, and especially
  `runs/probe/21-openroad-ioplacement/gcd.def`. Record present/missing,
  bytes, sha256, expected bytes/sha256, and match for every input. If inputs
  are missing or mismatched, use the existing committed `probe.sh env` +
  `probe.sh flow` regeneration path exactly once, never `probe.sh census`,
  then re-hash and record whether artifacts were reused or regenerated.
- Canonicalization must be deterministic and generated under gitignored
  `tests/designs/gf180mcu/runs/placement-probe/` on every run:
  - inside the pinned `ghcr.io/librelane/librelane:3.0.16` container;
  - read the pinned tech+cell LEFs and
    `runs/probe/21-openroad-ioplacement/gcd.def`;
  - mark instances whose OpenROAD master type is exactly `CORE` as
    `UNPLACED`, adapting sky130 `generate_ref.sh` step 3 rather than
    inventing a different transform;
  - write a scratch canonical floorplan DEF;
  - record command, exit code, runtime, logs, output hash, and pre/post
    counts by master type and placement status.
- The OpenROAD reference must run inside the pinned container on the exact
  same canonical DEF: read the pinned tt Liberty, tech+cell LEF, cell LEF,
  canonical DEF, and final SDC; run `global_placement -density 0.55` and
  `detailed_placement`; write a scratch reference placed DEF. Invalidate
  prior reference outputs before the container handoff so a handoff failure
  cannot compare against stale files. Record command, exit code, runtime,
  logs, OpenROAD version, output hash, and parse status.
- The grus-eda probe must be a separate host-side process after
  `cargo build --release -p grus-eda`:
  `grus-eda place --tlef <gf180 tlef> --lef <gf180 cell lef> --def
  <canonical DEF> --out-def <scratch ours DEF> --target-density 0.55`.
  Record argv, exit code, runtime, stdout/stderr files, parsed metrics,
  warnings, first error, output presence/hash, and build exit status. A
  nonzero exit or missing output must not erase later artifact/reference
  evidence already collected.
- Independently validate the grus-eda output DEF inside the pinned container:
  - read the same LEFs and output DEF;
  - run `check_placement -verbose` and capture its full output;
  - independently recompute HPWL with the same `getTermBBox` arithmetic used
    by the committed sky130 reference scripts before any detailed-placement
    mutation;
  - in a separate OpenROAD process, run `detailed_placement` on the output
    and capture total/average/max displacement and delta HPWL when printed.
  Do not use the post-`detailed_placement` mutated result as the grus-eda
  output.
- Recompute reference HPWL with the same `getTermBBox` arithmetic on the
  reference placed DEF. Compare reference and grus-eda HPWL only after both
  independent recomputations exist. If either is absent or unparsable, record
  comparison impossibility and classify the blocker instead of implying
  agreement or disagreement.
- Emit one compact committed `tests/designs/gf180mcu/placement_probe_census.json`
  (well under 1 MB) with environment, input hashes, reuse/regeneration
  decision, canonicalization summary, grus-eda probe summary, OpenROAD
  reference summary, validation summary, HPWL comparison, first blocking
  class, up to 20 warning/error excerpts, and an explicit `not_run` list.
  Full logs, DEFs, Tcl scripts, and large reports stay ignored under
  `tests/designs/gf180mcu/runs/placement-probe/`.
- Record method and measured narrative in
  `kurena/tasks/pdk-gf180-placement-probe/design/` and a dated entry in
  `docs/results/2026-12.md` (or the current monthly shard if this lands
  later). Update `docs/results.md` only in the same style as neighboring
  entries. Update `tests/designs/README.md` only if the gf180mcu probe
  inventory needs a precise cross-reference.

## Comparison rules

- Use target density `0.55` for both OpenROAD and grus-eda. Do not compare
  against the LibreLane final placed DEF as the primary reference; that flow
  includes additional steps. The primary reference is the clean OpenROAD
  rerun on the canonical DEF.
- HPWL comparison must use the same OpenROAD `getTermBBox` arithmetic for
  both outputs. Report signed DBU gap `(ours - reference)`, signed percent
  gap, absolute percent gap, and within/over the 5% measuring stick.
- Parse but do not rely solely on grus-eda stdout HPWL. Report the exact
  DBU difference between grus-eda stdout `final_hpwl` and OpenROAD's
  independent recomputation on the same output DEF.
- Do not treat `check_placement` or `detailed_placement` log success phrases
  as proof unless the command exit code, output excerpt, and parsed metrics
  are recorded. If a metric cannot be parsed, say so and classify it.
- A HPWL gap over 5%, nonzero placement violations, or nonzero displacement
  is a measured finding to report, not a bug to fix in this measurement-only
  ticket.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Any production Rust change, including site selection, row legalization,
  cell classification, HPWL arithmetic, or placement algorithm fixes.
- Congestion/global routing, placement-RC STA, SPEF, routing/DRT, DRC, CTS,
  power, IR-drop, multi-corner measurements, or picorv32 scaling.
- Implementing any item from the sky130 assumption inventory follow-up list.
- Multi-PDK command-line or configuration abstractions.
- Any gf180mcu, sg13g2, or multi-PDK support claim in README or status docs.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or large generated artifacts.
- Do not edit production Rust code, `Cargo.toml`, or `Cargo.lock`.
- Do not silently upgrade LibreLane/Ciel/OpenROAD/OpenSTA versions.
- OpenSTA is GPL: this ticket should not need OpenSTA; in any case use
  command output only and never read or copy its source.

## Files

- `tests/designs/gf180mcu/placement_probe.sh`
- `tests/designs/gf180mcu/emit_placement_probe.py`
- `tests/designs/gf180mcu/placement_probe_census.json`
- `tests/designs/README.md` only if the probe inventory entry needs a precise
  cross-reference
- `kurena/tasks/pdk-gf180-placement-probe/design/`
- `docs/results/2026-12.md` or the current monthly shard
- `docs/results.md`

## Verify

- `test-workspace`
- `clippy`
