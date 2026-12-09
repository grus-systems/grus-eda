# drt-met1-hull-penalty — probes

Artifact bootstrap + the Phase-A patch procedure. All probe
outputs are measurement artifacts under `runs/` — never goldens,
never committed (unless Phase B ships, in which case only the
shipped posture's regenerated goldens are committed).

## 1. Artifact bootstrap

| need | source | check |
|---|---|---|
| ours picorv32 DEF (cmp target) | `../drt-antenna-attrib/tests/designs/picorv32/picorv32.drt.ours.routed.def` or `../e7-antenna-refresh/…` (same file, verified this session) | `sha256` → `cc96fe38a035446d…`, 5,380,125 B == `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` |
| ours picorv32 log | sibling `…/runs/drt-ours/picorv32.drt.ours.log` | exists (~188 kB) |
| oroute picorv32 DEF | `tests/designs/picorv32/picorv32.routed.def` | not needed by arms (context only) |
| committed routed DEFs | `tests/designs/gcd/gcd.drt.ours.routed.def` (on disk); picorv32 ours DEF per above | `cmp` targets for masked controls |
| guides/placed | `tests/designs/{gcd,aes,picorv32}/*.{placed.def,guide}` | committed |
| PDK | `~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/{techlef/sky130_fd_sc_hd__nom.tlef,lef/sky130_fd_sc_hd.lef}` | same paths as `generate_drt_ours.sh` |
| aes baseline | **none committed** — the `masked` arm ×2 emits establish it; numbers must reproduce the predecessor's unrouted=3,122 / WL=228,134 µm / met1 share=0.1056 | decision.md §2 anchors |

If the sibling ours DEF is absent or sha-mismatched: regenerate via
`generate_drt_ours.sh picorv32` (~12 min detached) then
sha-verify against the committed reference JSON; mismatch →
route-drift stop (do not proceed to arms).

**WP0 baseline pinning** (before any arm):

- `grus-eda drc --json` on the committed picorv32 ours DEF and the
  committed gcd DEF → record per-rule findings + `antenna` block;
  expected picorv32 {met1.2:3, met3.6:1, total 4},
  antenna_nets=119; gcd all-zero. This pins the decision.md §3
  clause-4/5 reference compositions.
- `met1_underuse_census.py --single-def` on both committed DEFs →
  confirm met1_share/met2plus_share/unrouted_count reproduce
  decision.md §2 anchors (picorv32 0.0970/0.8910/1,814; gcd
  unrouted 70).

## 2. Phase-A patch procedure (working tree only)

1. Implement legs.md L1 (`graph.rs` HullMask priced-layer query +
   `unmask_layer`; `maze.rs` `MazeConfig.hull_met1_penalty`,
   `edge_cost` surcharge, plumbing; `main.rs` flag).
2. `cargo build --release -p grus-eda`;
   `cargo test --workspace --profile verify` + clippy green —
   the masked default must leave every existing pin untouched.
3. Capture `git diff` verbatim → `runs/drt-met1-hull-penalty/
   phase-a.patch` (also pasted into run-record.md).
4. Sanity emit before the sweep: one gcd `masked` leg — must be
   `cmp`-identical to `gcd.drt.ours.routed.def`. Mismatch → the
   patch's off-state is not inert; diagnose before any arm.

## 3. Emit argv (all legs)

```
target/release/grus-eda drt \
  --tlef $PDK_TLEF --lef $PDK_LEF \
  --def tests/designs/<d>/<d>.placed.def \
  --guide tests/designs/<d>/<d>.guide \
  --out-def tests/designs/<d>/runs/drt-met1-hull-penalty/<d>.<arm>.run<i>.def \
  --no-self-drc [--hull-met1-penalty <K>]
```

- `masked` = no penalty flag; `open` = `--hull-met1-penalty 0`;
  `pK` = `--hull-met1-penalty K`.
- `--no-self-drc` on every probe leg (findings come from the
  post-hoc `drc --json` re-check, keeping emit cost down and the
  measurement uniform); the shipped-path emit keeps self-DRC.
- No `--occ`/`--max-iters`/`--preset`/steer/ripup flags — default
  posture only (decision.md §1).
- Detached execution for picorv32; tee emit logs to
  `runs/drt-met1-hull-penalty/<d>.<arm>.run<i>.log`.

## 4. Revert evidence (measurement-only path)

If the verdict is not `shipped`: `git checkout -- crates/` (the
patch was never staged), rebuild, re-run the gcd masked sanity
emit → `cmp` vs committed DEF, record both diffs (apply + revert)
in run-record.md. `git status` must show zero `crates/` changes
before the docs commit.
