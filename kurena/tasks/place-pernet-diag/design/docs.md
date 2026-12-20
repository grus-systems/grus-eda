# place-pernet-diag — Documentation updates

## `docs/e2-placement.md`

Update the stage doc in the same commit so `docs/` stays in step with the code
(repo rule: keep docs in step; the E0 review dinged a spec that described
unimplemented behavior).

Changes:

1. In the `grus-eda place` synopsis near the end of the document, add the
   optional flag:

   ```bash
   grus-eda place \
     --tlef <path.tlef> \
     --lef <path.lef> \
     --def <floorplan.def> \
     --out-def <placed.def> \
     [--target-density 0.60] \
     [--diag-json <path.json>]
   ```

2. Add a short subsection after the CLI block, e.g.
   `#### Per-net HPWL diagnostics (--diag-json)`:

   - The flag is opt-in and does not change placement results or the DEF
     output.
   - It writes one JSON object (`schema_version: 1`) with per-net HPWL at two
     boundaries: `cg_initial_place` (after the star-model CG solve, before
     deterministic perturbation) and `global_placement` (the returned Nesterov
     solution, pre-legalization).
   - Document the field table: `net_id` (0-based DEF net index), `name`
     (resolved net name), `pin_count` (instance + primary I/O pins),
     `hpwl_um` (microns, `(max_x - min_x) + (max_y - min_y)`, `0.0` for nets
     with < 2 pins), `total_hpwl_um`, `boundary`, and the `solver` scalar
     cross-check fields.
   - State the units/basis explicitly: continuous-coordinate microns on the
     `WaWirelengthPrecomp` pin-offset surface; **not** legalized DBU HPWL and
     not comparable to `placed_hpwl_dbu` goldens without re-measurement.
   - Note that `phases.global_placement.total_hpwl_um ==
     solver.final_hpwl_um`, while `phases.cg_initial_place` is pre-perturbation
     and intentionally differs from `solver.initial_hpwl_um`.

Keep the subsection compact; the full schema lives in this design's
`schema.md` during planning, but the committed doc must be self-contained for
users of the flag.

## Not updated

- `README.md` stage table: `place` behavior is unchanged; the flag is a
  diagnostic extra, not a stage semantic.
- `docs/results*` shards: this ticket adds no reference-tool comparison. The
  byte-identical DEF check is self-consistency proven by the CLI test and the
  manual picorv32 `cmp` recorded in the commit message. If the implementer
  chooses to log the picorv32 run for transparency, it may append to the
  current monthly shard, but it is not required by the acceptance criteria.
- Probe harness / census files: explicitly out of scope.
