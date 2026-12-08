# Measurement — legs, commands, gates, census fill

All ours-side commands run in the task worktree, debug build
(`cargo build -p grus-eda`), this machine, sequential runs.
`$PDK` = `$HOME/.ciel/sky130A`. All artifacts stay in `/tmp` —
nothing under `tests/` is touched by legs (the `mbwu` fixture is
the sole planned committed addition, and only if item 5 proceeds
to a golden).

## 1. Common environment

```sh
cargo build -p grus-eda
PDK=$HOME/.ciel/sky130A
LIBS="--lib $PDK/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib \
      --tlef $PDK/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
      --lef $PDK/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef"
PICO_IN="--def tests/designs/picorv32/picorv32.placed.def \
         --sdc tests/designs/picorv32/picorv32.sdc"
GCD_IN="--def tests/designs/gcd/gcd.placed.def \
        --sdc tests/designs/gcd/gcd.sdc"
MBW_IN="--def tests/designs/microbench/mbw.def \
        --sdc tests/designs/microbench/mbw.sdc"
```

`picorv32.placed.def`, `tests/designs/gcd/power/gcd.vcd`
(≈18.8 MB, gitignored seed — there is no `gcd/gcd.vcd`),
`gcd.rcx.spef`, `gcd.guide`, `gcd.guide.ours.spef` are all present
in the worktree — verify with `ls` before legs; regenerate only
via the committed `generate_ref.sh` scripts if absent.

Every ours leg runs the binary **twice** into `.json` /
`.rep2.json` and `cmp`s them; any mismatch is a failed leg —
recorded, not averaged.

```sh
run_twice() {  # $1=tag  $2..=power args
  local tag=$1; shift
  ./target/debug/grus-eda power $LIBS "$@" \
      --json /tmp/n7rs-$tag.json > /tmp/n7rs-$tag.log 2>&1
  ./target/debug/grus-eda power $LIBS "$@" \
      --json /tmp/n7rs-$tag.rep2.json > /dev/null 2>&1
  cmp /tmp/n7rs-$tag.json /tmp/n7rs-$tag.rep2.json \
      || echo "NONDET: $tag"
}
```

## 2. Ours-side legs

| leg | args (after `$LIBS`) | items | expected |
|-----|----------------------|-------|----------|
| O-pico | `$PICO_IN --json` | 1 cross-check + control | `total_w` ≈ 1.4380144e-2 (−0.11 % vs OR feed 1.439582e-2); cyclic phase ≈ cap-96 runtime |
| O-gcd-0 | `$GCD_IN --vcd tests/designs/gcd/power/gcd.vcd` | 2, 3 | zero-wire switching ≈ 9.789e-5-class total (AP4 re-measure) |
| O-gcd-p | O-gcd-0 + `--parasitics placement` | 2 | placement-RC switching between zero-wire and SPEF |
| O-gcd-s | O-gcd-0 + `--spef tests/designs/gcd/gcd.rcx.spef` | 2 | SPEF switching highest of the three |
| O-gcd-g | O-gcd-0 + `--spef tests/designs/gcd/gcd.guide.ours.spef` | 2 (optional) | guide-RC-via-SPEF point on the wire-model curve |
| O-mbwu | `--def tests/designs/microbench/mbwu.def --sdc tests/designs/microbench/mbwu.sdc --vcd tests/designs/microbench/mbwu.vcd` | 5 | only after `mbwu.*` fixture exists; groups + `u_t` internal_w |
| O-mbw | `$MBW_IN --vcd tests/designs/microbench/mbw.vcd` | 3 context | reproduces committed `power_vcd` golden within test bounds |

Record per leg in `docs/results.md`: wall time, the Total row +
per-group rows (internal/switching/leakage/total_w) from the
JSON, `conditional_power_blocks` / `driven_nets_without_activity`
if present, and the `cmp` result.

`power` has **no guide-parasitics mode**: `PowerArgs` carries no
`--guide` and the mode match bails on `--parasitics guide`
(`ParasiticsMode::Guide` is `sta`-only). O-gcd-g therefore
substitutes the committed guide-parasitics SPEF
(`gcd.guide.ours.spef`, emitted by `generate_guide_ours_spef.sh`)
— a fourth point on the wire-model curve, not a true guide-RC
leg; record it as such.

**Item-1 cross-check detail**: O-pico's `total_w` confirms the
shipped cap-96 operating point; the per-pin miss quantification
itself comes from committed `trajectory.tsv` `s96` rows (no leg
needed — see `census.md` item 1). If O-pico's `total_w` differs
from 1.4380144e-2 by more than rounding, stop — the trajectory
data no longer describes the shipped iterate and item 1 needs a
fresh dump leg (`instrumentation.md` §A).

## 3. Microbench golden context (items 2–4)

```sh
cargo test -p grus-eda-core --lib power -- --nocapture
```

Runs the committed golden comparisons (`mb` SAIF+VCD, `mbw`
VCD+SAIF `when`-power, `mba` 12 activity sessions, `mbs`, `cp`).
The `mba` sessions' strict per-pin asserts are also the ours-side
measurement for items 4 and 7 — record pass/fail plus the
`activity_origin_counts`/`dead_*` diagnostic lines, not just the
test verdict. For census magnitudes beyond pass/fail, use the
ephemeral residual printer in `instrumentation.md` §B — the AP3
precedent ("temp-instrumented run of the committed test").

Item 4 needs **no leg**: both sides of the comparison are in the
committed `mba.activity.reference.json` (`s_full`: `y` per-pin vs
`u_xor/X` propagated).

## 4. OpenROAD probe legs (items 2, 5, 6)

Container: `ghcr.io/librelane/librelane:3.0.16`, repo mounted at
`/work` **and** the probe dir mounted at `/n7rs`
(`-v "$PWD:/work" -v /tmp/n7rs-or:/n7rs`), PDK at `/pdk`
(`PDK_ROOT=$HOME/.ciel` on host). Probes are ephemeral: host
script writes `.tcl` files under `/tmp/n7rs-or/`, runs
`openroad -no_init -no_splash -exit /n7rs/<probe>.tcl` once per
run, captures stdout to `/tmp/n7rs-or/out_<probe>[_rep2].txt`.
Each probe runs **twice**; the filtered stdout
(`grep -v '^\[INFO\|^\[WARNING\|^The NOWIREEXTENSIONATPIN\|^$'`)
must be `cmp`-clean — the `generate_activity_ref.sh` precedent.

Tcl is fed from files, never stdin (AGENTS.md §7 rule 3 — `!`
is history-expanded on stdin; write `[x] == 0`).

### OR-2 — gcd parasitic modes (item 2)

Base = committed `tests/designs/gcd/power/power_vcd_check.tcl`
verbatim (read_lef×2, read_liberty, read_def gcd.placed.def,
read_sdc, `read_vcd -scope gcd_tb/dut`, `report_power`).

| probe | delta vs base | question |
|-------|---------------|----------|
| `vcd_def` | none (verbatim copy) | OR default parasitic behavior on placed DEF |
| `vcd_placement` | `estimate_parasitics -placement` before `report_power` | does explicit placement estimate move switching? (= is default already estimating?) |
| `vcd_spef` | `read_spef /work/tests/designs/gcd/gcd.rcx.spef` before `report_power` | OR switching under the same extracted SPEF ours uses |

Parse the `report_power` group table (same ROW regex as
`generate_activity_ref.sh`). The mode-decomposition:

- OR wire-cap share ≈ `vcd_spef.sw − vcd_def.sw` (if read_spef
  replaces the estimate) or the placement/spef deltas directly.
- ours wire-cap share ≈ `O-gcd-s.sw − O-gcd-0.sw` per group.
- residual-after-wire-model = the activity/cap terms proper.

### OR-5 — mbwu `when`-on-unknown (item 5)

Only after `mbwu.def`/`mbwu.spe…`/`mbwu.vcd` exist (fixture spec
in `steps.md` §4). Probe `mbwu_vcd.tcl`:

```tcl
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/microbench/mbwu.def
read_sdc /work/tests/designs/microbench/mbwu.sdc
read_vcd -scope tb/dut /work/tests/designs/microbench/mbwu.vcd
report_activity_annotation
puts "ACTP clk [get_property [get_port clk] activity]"
puts "ACTP teb [get_property [get_port teb] activity]"
puts "ACTP z   [get_property [get_port z] activity]"
foreach p {u_t/A u_t/TE_B u_t/Z u_f/D u_f/CLK u_f/Q u_i/A u_i/Y} {
    puts "ACTI $p [get_property [get_pin $p] activity]"
}
report_power -digits 6
```

**Sanity gate before interpreting**: `u_t/A` (and `u_f/Q`,
`u_f/D`, `u_i/*`) must read `unknown`/`{0,0}` in OR *and* ours —
if OR labels the cone anything else (e.g. `input`), the fixture
doesn't exercise item 5; fix the cone, don't reinterpret.

**When-weight decomposition**: OR's Combinational `internal_w`
on `u_t` is compared against predictions computed from the
measured activities under hypotheses {`when:"A"` weight 0 /
`when:"!A"` weight 1 (ours), swapped, both-marginal, block
ignored}. The hypothesis matching OR's printed internal_w names
OpenSTA's semantics; ours is then checked against the same
prediction. `report_activity_annotation` + per-pin ACT rows are
the evidence.

### OR-6 — precedence probes on mba (item 6)

Base reads = the `mba_reads.tcl` pattern (lib/tlef/lef/`mba.def`/
`mba.sdc`). Each probe ends with the `mba_dump.tcl`-style ACT
dump scoped to the probed pins + `report_activity_annotation` +
`report_power -digits 6`.

| probe | commands (after reads) | measures |
|-------|------------------------|----------|
| `prec_ud` | `set_power_activity -input_ports [all_inputs] -activity 0.2 -duty 0.4` then `read_vcd -scope tb/dut .../mba_ports.vcd` | user-vs-dump on port nets `a`/`b` (source label + {d,P}) |
| `prec_pud` | `set_power_activity -pins <pin> -activity 0.9 -duty 0.9` then `read_vcd .../mba_full.vcd` | user(`-pins`)-vs-dump on one pin — try `[get_pins u_and/A]`; if ports needed, also try `[get_ports a]` and record which object form `-pins` accepts (p0 probe showed the command parses) |
| `prec_pi` | `-input_ports [all_inputs] -activity 0.2 -duty 0.4` **and** `-pins <same-port-or-pin> -activity 0.9 -duty 0.9`, both orders (two sub-sessions or one script with unset between) | `-pins`-vs-`-input_ports` precedence + order sensitivity |
| `prec_dup` | two `set_power_activity -pins <same pin>` calls with different `-activity`/`-duty` | duplicate `-pins` last-wins vs first-wins vs merge |

For `prec_pi`/`prec_pud`, if `-pins` refuses port objects, use an
instance pin that `-input_ports` cannot reach — then precedence
is untestable on that pair and the census records "not
expressible" rather than guessing. Dump `get_property` on every
affected pin + the annotation split each time.

Ours side needs **no leg**: the chosen orders are literal seed
order in `activity.rs`; the census compares OR's measured order
against them.

## 5. Consistency gates (before any verdict is written)

1. Every ours leg `cmp`-clean ×2; every OR probe filtered-stdout
   `cmp`-clean ×2.
2. O-pico `total_w` ≈ 1.4380144e-2 W (cap-96 operating point
   confirmed; else item 1 needs a fresh dump leg).
3. O-gcd-* legs reproduce the AP4-class group table (switching
   total ≈ 9.8e-5 zero-wire class) — a large deviation means the
   fixture/environment drifted; stop and record.
4. mbwu sanity gate (§OR-5) — both models label the `A`-cone
   `unknown {0,0}`.
5. `git status` clean of `crates/`; `tests/` shows no *modified*
   tracked files — untracked `mbwu.*` inputs may remain pending
   the commit/delete decision in `phase-b.md` §4b.
6. Microbench test suite green (committed goldens unchanged).

Any failure → stop; fix the leg or record it failed. Do not
census on corrupt data.

## 6. Census fill + landing records

1. Update `census.md`: measured columns + verdicts per item
   (demotions per `preregistration.md` §3 if Phase B selects).
2. `docs/results.md` entry: date, per-leg table (design, mode,
   reference/tool value, our value, delta, runtime, `cmp`
   result), the per-item census rollup, failed legs included.
3. `docs/status.md` N7 row + `docs/roadmap.md` N7 residual text:
   sharpened per verdict (measurement-only landing) or updated
   post-fix (Phase B).
4. Phase B only: `phase-b.md` gates.

## Files

- `kurena/tasks/n7-residual-sweep/design/` — this document set.
- `/tmp/n7rs-*`, `/tmp/n7rs-or/` — all leg artifacts (ephemeral).
- `tests/designs/microbench/mbwu.*` — only if item 5 proceeds.
- `crates/` — untouched in Phase A.
