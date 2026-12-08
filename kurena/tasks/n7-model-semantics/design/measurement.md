# Measurement — leg commands and recording format

All commands run in the task worktree
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/n7-model-semantics`),
debug build, this machine, sequential runs. `$PDK` =
`$HOME/.ciel/sky130A` (tests resolve PDK via `PDK_ROOT` or `~/.ciel`;
the CLI takes explicit paths).

## 0. Prerequisites

```sh
# picorv32 placed DEF is gitignored — regenerate if absent (loud-fail rule)
ls tests/designs/picorv32/picorv32.placed.def \
  || tests/designs/picorv32/generate_ref.sh

# tree-drift check: crates/ must be identical to the
# n7-cyclic-convergence landing before L0 is trusted
git diff 47e668f..HEAD -- crates/   # expect empty; record output
```

## 1. Build the ephemeral-instrumented binary

Apply the `GRUS_*` patch (`phase-a.md` §1) to
`crates/grus-eda-core/src/activity.rs`, then:

```sh
cargo build -p grus-eda   # debug; the measurement regime
```

Keep the patch as `/tmp/n7-model-instr.patch` (`git diff >
/tmp/n7-model-instr.patch`) so it can be re-applied after any rebuild
and reverted cleanly at the end.

## 2. Per-design power run (one leg = one env setting)

```sh
run_leg() {  # $1=design $2=leg-name; env vars preset by caller
  local d=$1 leg=$2
  local extra=""
  [ "$d" = picorv32 ] && \
    extra="--def tests/designs/picorv32/picorv32.placed.def --sdc tests/designs/picorv32/picorv32.sdc" || \
    extra="--def tests/designs/gcd/gcd.placed.def --sdc tests/designs/gcd/gcd.sdc"
  GRUS_MODEL_DUMP=/tmp/n7ms-$leg-$d \
  GRUS_PHASE_TIMING=1 \
    ./target/debug/grus-eda power \
      --lib "$PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
      --tlef "$PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef" \
      --lef "$PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef" \
      $extra \
      --json /tmp/n7ms-$leg-$d.json > /tmp/n7ms-$leg-$d.log 2>&1
  # determinism: second process, byte-compare
  GRUS_MODEL_DUMP=/tmp/n7ms-$leg-$d.dump2 \
    ./target/debug/grus-eda power \
      --lib "$PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
      --tlef "$PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef" \
      --lef "$PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef" \
      $extra \
      --json /tmp/n7ms-$leg-$d.rep2.json > /dev/null 2>&1
  cmp /tmp/n7ms-$leg-$d.json /tmp/n7ms-$leg-$d.rep2.json \
    || echo "NONDETERMINISTIC: $leg $d"
}
```

Env presets per leg (`legs.md`):

| leg | env |
|---|---|
| L0 | (dump only, overrides unset) |
| A-clip-off | `GRUS_SEQ_CLIP=off` |
| A-clip-k8 | `GRUS_SEQ_CLIP=8` |
| A-unknown-fair | `GRUS_UNKNOWN_SUPPLY=fair` |
| A-unknown-seed | `GRUS_UNKNOWN_SUPPLY=seed` |
| A-jacobi | `GRUS_CYCLIC_ORDER=jacobi` |
| V-`<name>`-S2048 | winner env + `GRUS_CYCLIC_MAX_SWEEPS=2048` |
| V-`<name>`-S8192 | winner env + `GRUS_CYCLIC_MAX_SWEEPS=8192` |
| A-comb | `GRUS_MODEL_COMB=1` (+ dump) |

Extract per leg from the JSON: `total_w` (ours `inst_feed_total_w`),
`groups[]` (Sequential/Combinational/Clock — compare against committed
`power_groups` in `*.irdrop.reference.json`),
`diagnostics.cyclic_unconverged`,
`diagnostics.activity_origin_counts`; from stderr/log:
`power.activity.cyclic` phase ms; wall from run timestamps.

## 3. Decomposition instrument

```sh
cargo test -p grus-eda-core --test irdrop \
  test_n7_power_decomposition -- --nocapture
```

Prints the group table (ours vs `power_groups`), `inst_feed_total_w`
ours-vs-OpenSTA delta, `activity_origin_counts`,
`cyclic_unconverged`, and top-10 per-instance `|Δtotal|` joined to
`components.tsv`. Run once per build that differs in the code path —
the test recomputes `estimate_power` itself and sees process env, so
per-leg group tables can also be taken from each leg's `power --json`
`groups` (preferred — already per-leg); the test is required for L0
and for the Phase-B build.

## 4. Census post-pass

`<prefix>.census.tsv` + `<prefix>.summary.txt` carry net ids and the
SCC/clip/unknown counters. The skip decisions (`legs.md`) read the
summary scalars directly. Per-instance power-reach joins (which
instances the unknown-reading / clip-binding candidates feed) reuse
the `test_n7_power_decomposition` top-divergence table and
`components.tsv` — a throwaway script/test, **not committed**; raw
artifacts stay in `/tmp`.

## 5. Recording format (`docs/results.md` entry)

One entry per phase, dated, with:

- build profile + machine + sequential-run note;
- the ephemeral patch hash/`git diff --stat` (reverted after);
- the `git diff 47e668f..HEAD -- crates/` result (tree-drift check);
- per-leg table: `leg | variant env | cap | sweeps | cyclic_unconverged | ours inst_feed_total_w | OpenSTA−ours | s | comb feed ours vs STA | seq feed ours vs STA | cyclic ms | wall | gcd total_w | cmp`;
- the L0 census summary (still_moving, giant SCC, clip bindings,
  unknown readers — the consistency-gate numbers);
- per-leg census deltas where relevant (e.g. clip_bound_evals under
  `off` must read 0 — a self-check that the knob took effect);
- every divergent or failed leg, with root cause;
- the verdict and the gate values that decided it.

## 6. Revert

```sh
git checkout -- crates/grus-eda-core/src/activity.rs   # or: git apply -R /tmp/n7-model-instr.patch
git status --short   # must show only kurena/tasks/.../design + docs changes
```

Phase A leaves `crates/` untouched. Phase B re-implements the winning
variant as a real (non-env) change per `phase-b.md`.
