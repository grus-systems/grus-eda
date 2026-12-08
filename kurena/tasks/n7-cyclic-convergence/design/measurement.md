# Measurement — leg commands and recording format

All commands run in the task worktree
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/n7-cyclic-convergence`),
debug build, this machine, sequential runs. `$PDK` =
`$HOME/.ciel/sky130A` (tests resolve PDK via `PDK_ROOT` or `~/.ciel`;
the CLI takes explicit paths).

## 0. Prerequisites

```sh
# picorv32 placed DEF is gitignored — regenerate if absent (loud-fail rule)
ls tests/designs/picorv32/picorv32.placed.def \
  || tests/designs/picorv32/generate_ref.sh
```

## 1. Build the ephemeral-instrumented binary

Apply the `GRUS_CYCLIC_*` patch (`phase-a.md` §1.2) to
`crates/grus-eda-core/src/activity.rs`, then:

```sh
cargo build -p grus-eda   # debug; the measurement regime
```

Keep the patch as `/tmp/n7-cyclic-instr.patch` (`git diff >
/tmp/n7-cyclic-instr.patch`) so it can be re-applied after any
rebuild and reverted cleanly at the end.

## 2. Per-design power run (one leg = one env setting)

```sh
run_leg() {  # $1=design $2=leg-name; env vars preset by caller
  local d=$1 leg=$2
  local extra=""
  [ "$d" = picorv32 ] && \
    extra="--def tests/designs/picorv32/picorv32.placed.def --sdc tests/designs/picorv32/picorv32.sdc" || \
    extra="--def tests/designs/gcd/gcd.placed.def --sdc tests/designs/gcd/gcd.sdc"
  GRUS_CYCLIC_DUMP=/tmp/n7-$leg-$d.dump \
  GRUS_PHASE_TIMING=1 \
    ./target/debug/grus-eda power \
      --lib "$PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
      --tlef "$PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef" \
      --lef "$PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef" \
      $extra \
      --json /tmp/n7-$leg-$d.json > /tmp/n7-$leg-$d.log 2>&1
  # determinism: second process, byte-compare
  GRUS_CYCLIC_DUMP=/tmp/n7-$leg-$d.dump2 \
    ./target/debug/grus-eda power \
      --lib "$PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
      --tlef "$PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef" \
      --lef "$PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef" \
      $extra \
      --json /tmp/n7-$leg-$d.rep2.json > /dev/null 2>&1
  cmp /tmp/n7-$leg-$d.json /tmp/n7-$leg-$d.rep2.json \
    || echo "NONDETERMINISTIC: $leg $d"
}
```

Env presets per leg (`options.md`):

| leg | env |
|---|---|
| L0 | (dump only, overrides unset) |
| S1024 | `GRUS_CYCLIC_MAX_SWEEPS=1024` |
| S2048 | `GRUS_CYCLIC_MAX_SWEEPS=2048` |
| S8192 | `GRUS_CYCLIC_MAX_SWEEPS=8192` |
| O-seqfirst | `GRUS_CYCLIC_ORDER=seq-then-topo` |
| O-netid | `GRUS_CYCLIC_ORDER=netid` |
| D05 | `GRUS_CYCLIC_DAMP=0.5` |
| D05-S2048 | `GRUS_CYCLIC_DAMP=0.5 GRUS_CYCLIC_MAX_SWEEPS=2048` |
| I-keepfill | `GRUS_CYCLIC_INIT=keepfill` (patch adds this knob) |

Extract per leg: `total_w` (ours `inst_feed_total_w`),
`diagnostics.cyclic_unconverged`,
`diagnostics.activity_origin_counts`, group totals, and the
`power.activity.cyclic` phase ms from stderr.

## 3. Decomposition instrument

```sh
cargo test -p grus-eda-core --test irdrop \
  test_n7_power_decomposition -- --nocapture
```

Prints the group table (ours vs `power_groups`), `inst_feed_total_w`
ours-vs-OpenSTA delta, `activity_origin_counts`,
`cyclic_unconverged`, and top-10 per-instance `|Δtotal|` joined to
`components.tsv`. Run once per build (it recomputes `estimate_power`
itself, so it reflects the patched code). This is the OpenSTA-side
comparison surface — no GPL source involved.

## 4. Candidate-census post-pass

The dump's `*.candidates.tsv` + `*.unconverged.txt` carry net ids.
Join to identity in a throwaway Rust test or Python over the same
`DesignDb` (not committed): `design.net_driver(NetId)` →
`design.pin_cells[pin]` → `design.cell_names[cell]` (LEF cell name)
and `design.pin_names[pin]`; Liberty cell via
`design.cell_lib_ids[cell]` → `lib.cells[..]`; `function` shape via
the interned `LibPin.function` string. Emit the §2 census tables for
`docs/results.md`.

## 5. Recording format (`docs/results.md` entry)

One entry per phase, dated, with:

- build profile + machine + sequential-run note;
- the ephemeral patch hash/`git diff --stat` (reverted after);
- per-leg table: `leg | cap | order | damp | init | sweeps | cyclic_unconverged | ours inst_feed_total_w | OpenSTA feed | delta (OpenSTA−ours) | s | cyclic phase ms | wall`;
- the L0 per-sweep table summary (not all 512 lines — the shape:
  plateau sweep, final `changed`, `dirty_next/live` last-100 mean,
  `max/mean_rel_dd` endpoints);
- the census tables (identity/topo/layer/SCC mixes);
- every divergent or failed leg, with root cause;
- the verdict and the gate values that decided it.

## 6. Revert

```sh
git checkout -- crates/grus-eda-core/src/activity.rs   # or: git apply -R /tmp/n7-cyclic-instr.patch
git status --short   # must show only kurena/tasks/.../design + docs changes
```

Phase A leaves `crates/` untouched. Phase B re-implements the winning
leg as a real (non-env) change per `phase-b.md`.
