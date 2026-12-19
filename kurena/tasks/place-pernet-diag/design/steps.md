# place-pernet-diag — Implementation steps

Order is chosen so each step compiles and the risky solver-boundary change lands
before the CLI surface.

## 1. Per-net HPWL collector (`wirelength.rs`)

- Add `PerNetHpwl` and `compute_per_net_hpwl_um` per `api.md`.
- Extract the bbox/pin-position loop currently inline in `compute_hpwl_um`
  into `net_hpwl_um` and call it from both `compute_hpwl_um` (keeping the
  `pins.len() <= 1` skip) and `compute_per_net_hpwl_um` (emitting every net,
  including zeros).
- Add the synthetic unit test described in `tests.md`.
- Verify: `cargo test -p grus-eda-core wirelength` passes.

## 2. Nesterov diagnostic plumbing (`nesterov.rs`)

- Add `NesterovNetDiag` and `run_nesterov_placement_with_diag`.
- Rename the existing body to `run_nesterov_placement_impl(..., diag, collect_diag)`;
  `run_nesterov_placement` wraps it with `collect_diag = false`.
- Insert the two guarded captures at the boundaries in `api.md`. Do not move
  `drop(t_init)`, the perturbation loop, the `v_x/v_y` clone, the Nesterov loop,
  or the post-loop overflow recheck.
- Add the identity test described in `tests.md`.
- Verify: `cargo test -p grus-eda-core nesterov` passes.

## 3. CLI flag and JSON report (`main.rs`)

- Add `diag_json: Option<PathBuf>` to `PlaceArgs`.
- Branch to `run_nesterov_placement_with_diag` only when the flag is present;
  otherwise call the unchanged `run_nesterov_placement`.
- Add `PlaceDiag*` serde structs and `build_place_diag_report` per `api.md`.
- Write the JSON after `write_def` succeeds; print the `Wrote ...` line.
- Extend the parser smoke in `crates/grus-eda/src/tests.rs` to accept
  `--diag-json`.
- Add the CLI byte-identical + schema test described in `tests.md`.
- Verify: `cargo test -p grus-eda cli_place_diag_json` (or the exact name)
  passes.

## 4. Docs and version

- Update `docs/e2-placement.md`: add `[--diag-json <path>]` to the `place`
  synopsis and a short "Per-net HPWL diagnostics" subsection pointing at the
  schema (fields, units, net identification). Keep it consistent with
  `schema.md`.
- Bump `[workspace.package] version` in root `Cargo.toml` from `0.18.24` to
  `0.18.25` in the same commit (additive feature → patch bump under 0.x).

## 5. Verification gates

Run before committing:

```bash
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Byte-identical proof:

- Automated: the `cli_place_diag_json` test runs `grus-eda place` on
  `tests/designs/gcd/gcd.floorplan.def` twice (with and without
  `--diag-json`) and asserts the two DEF outputs are byte-identical, then
  parses the JSON and checks schema/consistency fields.
- Manual picorv32 leg (record commands + `cmp` result in the commit message):

```bash
SKY130=~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
cargo run --release -p grus-eda -- place \
  --tlef "$SKY130/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef  "$SKY130/lef/sky130_fd_sc_hd.lef" \
  --def  tests/designs/picorv32/picorv32.floorplan.def \
  --out-def /tmp/pico_plain.def
cargo run --release -p grus-eda -- place \
  --tlef "$SKY130/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef  "$SKY130/lef/sky130_fd_sc_hd.lef" \
  --def  tests/designs/picorv32/picorv32.floorplan.def \
  --out-def /tmp/pico_diag.def \
  --diag-json /tmp/pico_diag.json
cmp /tmp/pico_plain.def /tmp/pico_diag.def
```

State explicitly in the commit message which legs were run. If picorv32
place inputs are unavailable in the worktree, generate them per
`docs/e3-sta.md` Section 6 first, or record that the leg was not run and rely
on the gcd automated test + core identity test.

## 6. Commit

One commit containing the core collector, Nesterov plumbing, CLI flag/report,
tests, docs update, and the `Cargo.toml` version bump. Commit message should
name the boundary choices (`cg_initial_place` pre-perturbation,
`global_placement` pre-legalization), the byte-identical verification legs
run, and the schema location (`docs/e2-placement.md`).
