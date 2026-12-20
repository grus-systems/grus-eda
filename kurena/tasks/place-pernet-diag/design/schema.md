# place-pernet-diag — Diagnostic JSON schema

`grus-eda place --diag-json <path>` writes one JSON object. `schema_version`
is `1`; consumers should reject unknown major versions.

## Top level

| field | type | meaning |
|---|---|---|
| `schema_version` | integer | `1` |
| `design` | string | `design_db.design_name` (DEF `DESIGN` name) |
| `input_def` | string | the `--def` path as passed on the command line |
| `target_density` | number | the `--target-density` value used for this run |
| `dbu_per_micron` | integer | DEF database units per micron (`design_db.dbu_per_micron`) |
| `wirelength_unit` | string | always `"um"` — HPWL values are microns, not DBU |
| `position_basis` | string | constant describing the coordinate basis (below) |
| `solver` | object | scalar `NesterovResult` fields for cross-checking |
| `phases` | object | the two per-net captures, fixed keys below |

`position_basis` is the constant string:

> `"cell lower-left origin + WaWirelengthPrecomp pin offset, microns; primary I/O pins absolute; continuous global-placement coordinates, pre-legalization"`

## `solver`

Copied from `NesterovResult` so consumers can relate the per-net phases to
the scalars already printed on stdout:

| field | type | meaning |
|---|---|---|
| `iterations` | integer | Nesterov iterations executed |
| `converged` | boolean | `NesterovResult::converged` |
| `initial_overflow` | number | overflow after initialization |
| `final_overflow` | number | overflow on the returned solution |
| `initial_hpwl_um` | number | total HPWL **after** deterministic perturbation |
| `final_hpwl_um` | number | total HPWL on the returned solution |

`phases.global_placement.total_hpwl_um` equals `solver.final_hpwl_um`
(same per-net values summed in the same order). `solver.initial_hpwl_um`
does **not** equal `phases.cg_initial_place.total_hpwl_um`: the former is
measured after the deterministic perturbation, the latter before it.

## `phases`

Fixed keys, serialized in declaration order:

- `cg_initial_place` — boundary string: `"after cg_initial_place, before deterministic perturbation and Nesterov iterations"`
- `global_placement` — boundary string: `"returned Nesterov solution before legalization"`

Each phase object:

| field | type | meaning |
|---|---|---|
| `boundary` | string | human-readable phase boundary (above) |
| `net_count` | integer | `nets.len()`; equals `design_db.num_nets()` |
| `total_hpwl_um` | number | `sum(nets[].hpwl_um)` in `net_id` order |
| `nets` | array | one entry per net, sorted by `net_id` ascending |

Each `nets[]` entry:

| field | type | meaning |
| --- | --- | --- |
| `net_id` | integer | 0-based index into the DEF net list (`design_db.net_names`) |
| `name` | string | resolved net name (DEF-escaped spelling resolved through the interner) |
| `pin_count` | integer | number of pins on the net, including primary I/O pins |
| `hpwl_um` | number | `(max_x - min_x) + (max_y - min_y)` in microns; `0.0` for nets with fewer than 2 pins |

## Consistency rules consumers may rely on

- `phases.*.nets` is emitted in `net_id` order; `net_id` values are
  contiguous `0..net_count-1`.
- `pin_count` matches the DEF net's pin count (instance pins + primary I/O).
- `total_hpwl_um` is the arithmetic sum of `nets[].hpwl_um` in array order;
  it is not re-rounded or re-normalized.
- HPWL is continuous-coordinate, pre-legalization, microns. It is **not**
  comparable to legalized DEF HPWL in DBU without re-measurement.

## Example (truncated)

```json
{
  "schema_version": 1,
  "design": "gcd",
  "input_def": "tests/designs/gcd/gcd.floorplan.def",
  "target_density": 0.6,
  "dbu_per_micron": 1000,
  "wirelength_unit": "um",
  "position_basis": "cell lower-left origin + WaWirelengthPrecomp pin offset, microns; primary I/O pins absolute; continuous global-placement coordinates, pre-legalization",
  "solver": {
    "iterations": 178,
    "converged": true,
    "initial_overflow": 0.8088,
    "final_overflow": 0.0986,
    "initial_hpwl_um": 4141.41,
    "final_hpwl_um": 4109.20
  },
  "phases": {
    "cg_initial_place": {
      "boundary": "after cg_initial_place, before deterministic perturbation and Nesterov iterations",
      "net_count": 269,
      "total_hpwl_um": 4055.5,
      "nets": [
        {"net_id": 0, "name": "net0", "pin_count": 4, "hpwl_um": 12.3}
      ]
    },
    "global_placement": {
      "boundary": "returned Nesterov solution before legalization",
      "net_count": 269,
      "total_hpwl_um": 4109.2,
      "nets": [
        {"net_id": 0, "name": "net0", "pin_count": 4, "hpwl_um": 15.7}
      ]
    }
  }
}
```
