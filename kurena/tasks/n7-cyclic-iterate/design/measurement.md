# Measurement — legs, join, trajectory table, rollup

All commands run in the task worktree, debug build
(`cargo build -p grus-eda`), this machine, sequential runs.
`$PDK` = `$HOME/.ciel/sky130A`. `picorv32.placed.def` is gitignored —
regenerate via `tests/designs/picorv32/generate_ref.sh` only if
absent (it is present in this worktree).

## 1. Build the instrumented binary

```sh
git apply /tmp/n7ag-instr.patch          # or reconstruct per instrumentation.md §1
# + the .traj.tsv hunk per instrumentation.md §2
git diff > /tmp/n7it-instr.patch         # composed patch, kept for revert/re-apply
cargo build -p grus-eda                  # debug — the measurement regime
```

## 2. Legs

```sh
PDK=$HOME/.ciel/sky130A
LIBS="--lib $PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib \
      --tlef $PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
      --lef $PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef"
PICO_IN="--def tests/designs/picorv32/picorv32.placed.def \
         --sdc tests/designs/picorv32/picorv32.sdc"
GCD_IN="--def tests/designs/gcd/gcd.placed.def \
        --sdc tests/designs/gcd/gcd.sdc"

run_leg() {  # $1=tag $2=design picorv32|gcd $3=extra-env (may be empty)
  local tag=$1 d=$2 xtra=$3 inp
  if [ "$d" = picorv32 ]; then inp="$PICO_IN"; else inp="$GCD_IN"; fi
  env $xtra GRUS_MODEL_DUMP=/tmp/n7it-$tag-$d.dump GRUS_PHASE_TIMING=1 \
    ./target/debug/grus-eda power $LIBS $inp \
    --json /tmp/n7it-$tag-$d.json > /tmp/n7it-$tag-$d.log 2>&1
  env $xtra GRUS_MODEL_DUMP=/tmp/n7it-$tag-$d.dump2 \
    ./target/debug/grus-eda power $LIBS $inp \
    --json /tmp/n7it-$tag-$d.rep2.json > /dev/null 2>&1
  cmp /tmp/n7it-$tag-$d.json /tmp/n7it-$tag-$d.rep2.json \
    || echo "NONDET json: $tag $d"
  for f in traj.tsv census.tsv nets.tsv summary.txt; do
    cmp /tmp/n7it-$tag-$d.dump.$f /tmp/n7it-$tag-$d.dump2.$f \
      || echo "NONDET $f: $tag $d"
  done
}

run_leg l0      picorv32 ""
run_leg s1024   picorv32 "GRUS_CYCLIC_MAX_SWEEPS=1024"
run_leg s2048   picorv32 "GRUS_CYCLIC_MAX_SWEEPS=2048"
run_leg g0      gcd      ""
```

Every emitted artifact (`.json` + the four dump files) is compared
across the two processes; any `NONDET` line is a failed leg —
recorded, not averaged.

Leg matrix:

| leg | design | env | expected |
|---|---|---|---|
| L0 | picorv32 | (dump only) | cap 512, `cyclic_unconverged=5922`, ~1.2 s cyclic phase debug (n7-activity-golden measured 1220 ms on this patch family; n7-cyclic-convergence's heavier patch recorded 1.8 s) |
| S1024 | picorv32 | `GRUS_CYCLIC_MAX_SWEEPS=1024` | cap 1024, ~5,868 unconverged |
| S2048 | picorv32 | `GRUS_CYCLIC_MAX_SWEEPS=2048` | cap 2048, ~5,859 unconverged |
| G0 | gcd | (dump only) | converges ~34 sweeps, `cyclic_unconverged=0`, control |

Expected runtime: picorv32 legs ~2–15 s each (S2048 ~5–7 s cyclic
phase debug — scales ~linearly with cap from the L0 measurement);
dumps add < 1 s I/O. All dumps,
JSONs, logs stay in `/tmp` — nothing under `tests/` is touched.

Record per leg in `docs/results.md`: wall time, `power.activity.cyclic`
phase ms (`GRUS_PHASE_TIMING=1` stderr), `cyclic_unconverged`,
`total_w` from the JSON, and the `cmp` results.

## 3. Consistency gates (before classification)

1. **Output invariance**: unpatched vs patched `power --json` on
   picorv32 and gcd, patched run with `GRUS_MODEL_DUMP` set — `cmp`
   clean (re-proves the new hunk is read-only).
2. **L0 census gate**: `.summary.txt` scalars match
   `instrumentation.md` §3.
3. **Prefix consistency**: join script asserts the three legs'
   `.traj.tsv` agree on every `(net, sweep)` with `sweep ≤ 512`
   (values `==` at `{:.6e}` precision — bit-identical strings).
4. **Final consistency**: L0 `.nets.tsv` rows for the 48 manifest
   nets equal `picorv32.activity.ours.tsv` `prob_one`/`density`.
5. **Two-process `cmp`** clean on every artifact of every leg.

Any failure → stop; fix instrumentation or record the leg as failed.
Do not classify on corrupt data.

## 4. Trajectory table build (join)

One python3 heredoc, recorded **verbatim** in `docs/results.md` (the
`n7-activity-golden` join-command precedent — no committed script;
the spec's Files list has no `tests/designs/` script slot). Inputs:

- `tests/designs/picorv32/pico_act_pins.tsv` — manifest (`pin`,
  `net`, `net_name`, `kind`, `stratum`, `still_moving`, `rho`,
  `topo_level`, `scc_size` — header order verbatim);
- `/tmp/n7it-{l0,s1024,s2048}-picorv32.dump{,2}.traj.tsv` — merged
  (dedupe by `(net, sweep)`, assert identical);
- `/tmp/n7it-{l0,s1024,s2048}-picorv32.dump.nets.tsv` — leg finals;
- `tests/designs/picorv32/picorv32.activity.reference.json` —
  OpenSTA `(density, prob)` per pin;
- `tests/designs/picorv32/picorv32.activity.ours.tsv` — shipped
  values cross-check.

Join keys: manifest `net` ↔ traj `net` (u32); manifest `pin` ↔
golden `activity` key ↔ ours TSV `pin`. Assert the pin/net sets are
1:1:1 — a missing/extra key is a loud failure.

Per `(pin, checkpoint)` emit one row of `trajectory.tsv` (committed
to `kurena/tasks/n7-cyclic-iterate/design/`):

```
pin\tnet\tstratum\tkind\tstill_moving\tcheckpoint\tsweep\tprob_one\tdensity_rate\tr_d\tdP\tin_band\tdp_ok
```

- `checkpoint` ∈ {`s1`,`s2`,…,`s2048`} (sweep number) ∪
  {`final@512`,`final@1024`,`final@2048`,`shipped`}; `sweep` = the
  integer or `-` for finals/`shipped`.
- `prob_one`/`density_rate` = ours values verbatim (`none` for
  `prob_one: None`, which cannot occur for propagated pins — a `none`
  here is itself a finding).
- `r_d`, `dP`, `in_band`, `dp_ok` computed per
  `preregistration.md` §3 — degenerate (`d_sta = 0`) rows use the
  absolute `d ≤ 1.0` band rule; `r_d` prints the literal
  `inf`/`0/0`/`0` per the comparison.md convention.
- Every pin emits a `shipped` row (the `picorv32.activity.ours.tsv`
  value — the L0 cross-check); in-set pins additionally emit the
  merged sweep-checkpoint set (union over legs, deduped by
  `(net, sweep)` — prefix-identical, asserted by the §3 gate) plus
  one `final@*` row per leg (`final@512`/`final@1024`/`final@2048`
  differ across legs — they are different caps' shipped values).
  Pins with no traj rows (not `in_set`) emit only `shipped`.

Row count ≈ 48 × (≤30 sweep points present + 3 finals) ≈ 1.6 k rows.

## 5. Classification + rollup

A second heredoc (also recorded verbatim) applies
`preregistration.md` §4–§5 to `trajectory.tsv` + manifest and emits
`classification.md` under `design/`:

- the 48-row per-pin table: class, `k*`, `r_d(k*)`, `ΔP(k*)`,
  `dp_ok(k*)`, `k_first`/`k_last`, `dirs`, `n_rev`, `n_points`,
  per-leg final `r_d`/`ΔP`, `single_point`/`on-trajectory-2d`/
  `crossed_between` flags, plus the manifest identity fields
  (`stratum`, `kind`, `still_moving`, `rho`, `topo_level`,
  `scc_size`) per `preregistration.md` §4;
- stratum rollup tables (in-SCC vs ctrl, comb vs seq, rho_pos vs
  rho_zero, still-moving vs converged) with class histograms,
  on-trajectory shares, median `k*`, `on-trajectory-2d` shares;
- the verdict-population readout: the 32 still-moving in-SCC pins'
  class counts vs the §6 thresholds, the `k*` distribution, and the
  named verdict (`iteration-semantics` / `fixed-point-gap` /
  `mixed`, with the `density-only` qualifier when applicable).

The verdict-of-record is then written into `docs/results.md` with
the leg table, the §3 consistency-gate results, the stratum rollup
tables (§5 groups — class histograms, on-trajectory shares, median
`k*`, `on-trajectory-2d` shares), the 32-pin verdict-population
readout, the `k*` distribution, runtimes, and every
divergent/failed leg — including, if any, legs that failed
determinism or consistency. `docs/results.md` carries the rollup +
verdict and points at `design/trajectory.tsv` (per-pin × checkpoint
data) and `design/classification.md` (the authoritative 48-row
per-pin classification) — the spec's trajectory-table/classification
record.

## 6. Revert + gates

```sh
git apply -R /tmp/n7it-instr.patch
git status --short    # no crates/ changes
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Phase A lands: `design/{preregistration,instrumentation,
measurement,overview,phase-b,steps,verification}.md` +
`trajectory.tsv` + `classification.md` + `docs/results.md` +
`docs/status.md`. No version bump.

## Files

- `kurena/tasks/n7-cyclic-iterate/design/` — this document set +
  `trajectory.tsv` + `classification.md`.
- `crates/grus-eda-core/src/activity.rs` — ephemeral only, reverted.
- `docs/results.md`, `docs/status.md` — edited.
- `tests/designs/**` — untouched (all artifacts in `/tmp`).
