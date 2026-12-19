# place-pernet-diag — API design

All new public surface is additive. No existing signature changes except the
internal Nesterov implementation gaining two trailing parameters.

## Core: `crates/grus-eda-core/src/placement/wirelength.rs`

Add a per-net record next to `compute_hpwl_um`:

```rust
/// Per-net HPWL contribution on the continuous-coordinate wirelength
/// surface used by global placement (microns). Diagnostic-only; the core
/// does not serialize it — the CLI maps it into its report structs.
#[derive(Clone, Debug, PartialEq)]
pub struct PerNetHpwl {
    /// Index into `design_db.net_names` / `design_db.net_pin_ids` CSR.
    pub net_id: u32,
    /// `design_db.net_pins(NetId(net_id)).len()` — instance + primary I/O pins.
    pub pin_count: usize,
    /// `(max_x - min_x) + (max_y - min_y)` in microns; 0.0 for nets with
    /// fewer than two pins (same contribution as `compute_hpwl_um`).
    pub hpwl_um: f64,
}
```

Factor the per-net bbox body out of `compute_hpwl_um` so both paths share one
implementation:

```rust
fn net_hpwl_um(
    design_db: &DesignDb,
    precomp: &WaWirelengthPrecomp,
    pins: &[PinId],
    cell_x_um: &[f32],
    cell_y_um: &[f32],
) -> f64
```

Rules for `net_hpwl_um`:

- `pins.len() <= 1` → `0.0` (covers empty and single-pin nets).
- Otherwise iterate `pins` exactly as `compute_hpwl_um` does today:
  `design_db.pin_cells[p]` is `Option<CellId>` — `Some(cell)` is an instance
  pin accumulating `cell_x_um[c] + precomp.pin_dx_um[p]`,
  `cell_y_um[c] + precomp.pin_dy_um[p]`; `None` is a primary I/O pin
  accumulating the absolute `precomp.pin_dx_um[p]`, `precomp.pin_dy_um[p]`.
- `x_min/x_max/y_min/y_max` start at `f32::INFINITY`/`NEG_INFINITY`; the span
  is `(x_max - x_min).max(0.0) + (y_max - y_min).max(0.0)` cast to `f64`,
  identical to the existing scalar path.

Keep `compute_hpwl_um`'s `if pins.len() <= 1 { continue; }` guard and have it
call `net_hpwl_um` for the rest, so the scalar path's operation order and
results are unchanged.

Add the collector, taking the same precomputed surface as `compute_hpwl_um`
so the Nesterov loop can reuse its existing `wl_precomp`:

```rust
/// Per-net HPWL on the same surface as `compute_hpwl_um`, emitted for
/// every net in `net_id` order (including zero-HPWL nets).
pub fn compute_per_net_hpwl_um(
    design_db: &DesignDb,
    precomp: &WaWirelengthPrecomp,
    cell_x_um: &[f32],
    cell_y_um: &[f32],
) -> Vec<PerNetHpwl>
```

- Same `assert_eq!` length checks as `compute_hpwl_um`
  (`cell_x_um.len() == design_db.num_cells()`, `cell_y_um` likewise).
- Iterates `net_id in 0..design_db.num_nets()` and pushes one `PerNetHpwl`
  per net via `net_hpwl_um`, so `result.len() == design_db.num_nets()`.
- `net_id` is `net as u32`; `pin_count` is `pins.len()`; `hpwl_um` is the
  `net_hpwl_um` return value.

## Core: `crates/grus-eda-core/src/placement/nesterov.rs`

Add the diagnostic container and entry point:

```rust
/// Per-net HPWL captured at the two global-placement boundaries. Each
/// vector is in `PerNetHpwl.net_id` order (0..num_nets).
#[derive(Clone, Debug, Default)]
pub struct NesterovNetDiag {
    /// After `cg_initial_place` returns, before deterministic perturbation.
    pub cg_initial_place: Vec<PerNetHpwl>,
    /// On the returned Nesterov solution, pre-legalization.
    pub global_placement: Vec<PerNetHpwl>,
}

pub fn run_nesterov_placement_with_diag(
    design_db: &DesignDb,
    tech_db: &TechDb,
    config: &NesterovConfig,
) -> (NesterovResult, NesterovNetDiag)
```

Implementation shape:

- Rename the current `run_nesterov_placement` body to a private
  `run_nesterov_placement_impl(design_db, tech_db, config, diag: &mut
  NesterovNetDiag, collect_diag: bool) -> NesterovResult`.
- `run_nesterov_placement` becomes:
  `let mut diag = NesterovNetDiag::default();` then
  `run_nesterov_placement_impl(..., &mut diag, false)` and returns only the
  `NesterovResult`.
- `run_nesterov_placement_with_diag` does the same with `collect_diag = true`
  and returns `(result, diag)`.
- Add `compute_per_net_hpwl_um` and `PerNetHpwl` to the existing
  `crate::placement::wirelength::{...}` import.

Capture points inside `run_nesterov_placement_impl` (both guarded by
`if collect_diag`):

1. After `cg_initial_place(...)` returns and after `drop(t_init)` (currently
   line ~294), before the deterministic perturbation loop (currently
   line ~297):
   `diag.cg_initial_place = compute_per_net_hpwl_um(design_db, &wl_precomp, &u_x, &u_y);`
   `u_x`/`u_y` are the `Vec<f32>` initializer buffers; pass immutable
   reborrows.
2. After `let final_hpwl_um = compute_hpwl_um(design_db, &wl_precomp, &u_x,
   &u_y);` (currently line ~486) and before `NesterovResult { ... }`:
   `diag.global_placement = compute_per_net_hpwl_um(design_db, &wl_precomp,
   &u_x, &u_y);`
   At this point `u_x`/`u_y` are the buffers moved into
   `NesterovResult::cell_x_um`/`cell_y_um`.

Both calls are read-only with respect to solver state: `compute_per_net_hpwl_um`
reuses the already-built `wl_precomp` (pin offsets are position-independent)
and reads `u_x`/`u_y` without mutation. When `collect_diag == false` neither
call executes, so the default path executes exactly the pre-change instruction
stream. `wl_precomp` is `Clone` but no clone is needed — the captures borrow it
immutably alongside the solver's own uses.

## CLI: `crates/grus-eda/src/main.rs`

`PlaceArgs` (currently `tlef`/`lef`/`def`/`out_def`/`target_density`) gains:

```rust
#[arg(
    long,
    help = "Write per-net HPWL diagnostic JSON at the global-placement phase boundaries to this path"
)]
diag_json: Option<PathBuf>,
```

In the `Commands::Place` arm (currently `run_nesterov_placement` at
`main.rs:2111`):

```rust
let (gp_res, net_diag) = if args.diag_json.is_some() {
    let (res, diag) = grus_eda_core::placement::run_nesterov_placement_with_diag(
        &design_db, &tech_db, &config,
    );
    (res, Some(diag))
} else {
    (
        grus_eda_core::placement::run_nesterov_placement(&design_db, &tech_db, &config),
        None,
    )
};
```

`gp_res` still feeds the existing summary print and `legalize_placement`
unchanged. After `write_def(...)` succeeds (currently `main.rs:2164`) and
before/around the timing report block:

```rust
if let Some(path) = &args.diag_json {
    let diag = net_diag.as_ref().expect("diag collected when --diag-json is set");
    let report = build_place_diag_report(&design_db, &args.def, args.target_density, &gp_res, diag);
    std::fs::write(path, serde_json::to_string_pretty(&report)?)?;
    println!("Wrote placement diagnostic JSON to {:?}", path);
}
```

`net_diag` is `Option<NesterovNetDiag>`; the `expect` is unreachable because
the flag and the collection branch are the same condition.

Report structs (CLI-local, mirroring the `DrcJsonReport` precedent — the core
diag types stay serde-free):

```rust
#[derive(serde::Serialize)]
struct PlaceDiagReport<'a> {
    schema_version: u32,           // 1
    design: &'a str,               // design_db.design_name
    input_def: String,             // args.def.display().to_string()
    target_density: f32,
    dbu_per_micron: i32,           // design_db.dbu_per_micron
    wirelength_unit: &'static str, // "um"
    position_basis: &'static str,  // constant, see schema.md
    solver: PlaceDiagSolver,
    phases: PlaceDiagPhases,
}

#[derive(serde::Serialize)]
struct PlaceDiagSolver {
    iterations: usize,
    converged: bool,
    initial_overflow: f32,   // NesterovResult fields, f32 not f64
    final_overflow: f32,
    initial_hpwl_um: f64,
    final_hpwl_um: f64,       // == phases.global_placement.total_hpwl_um
}

#[derive(serde::Serialize)]
struct PlaceDiagPhases {
    cg_initial_place: PlaceDiagPhase,
    global_placement: PlaceDiagPhase,
}

#[derive(serde::Serialize)]
struct PlaceDiagPhase {
    boundary: &'static str,
    net_count: usize,
    total_hpwl_um: f64,       // sum of nets[].hpwl_um in net_id order
    nets: Vec<PlaceDiagNet>,
}

#[derive(serde::Serialize)]
struct PlaceDiagNet {
    net_id: u32,
    name: String,             // design_db.strings.resolve(design_db.net_names[net_id])
    pin_count: usize,
    hpwl_um: f64,
}
```

`build_place_diag_report` has signature:

```rust
fn build_place_diag_report<'a>(
    design_db: &'a grus_eda_core::design_db::DesignDb,
    input_def: &Path,
    target_density: f32,
    gp_res: &grus_eda_core::placement::NesterovResult,
    diag: &grus_eda_core::placement::NesterovNetDiag,
) -> PlaceDiagReport<'a>
```

It maps each `PerNetHpwl` to `PlaceDiagNet`, resolving
`name` through `design_db.strings.resolve(design_db.net_names[net_id as usize])`
(the canonical unescaped DEF name — same symbol the DEF writer uses).
`total_hpwl_um` is `nets.iter().map(|n| n.hpwl_um).sum::<f64>()` accumulated in
`net_id` order — identical operand order to `compute_hpwl_um`, so
`phases.global_placement.total_hpwl_um == solver.final_hpwl_um` exactly.

## Files touched by this API

- `crates/grus-eda-core/src/placement/wirelength.rs`
- `crates/grus-eda-core/src/placement/nesterov.rs`
- `crates/grus-eda/src/main.rs`
