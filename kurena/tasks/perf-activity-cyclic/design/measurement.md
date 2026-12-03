# perf-activity-cyclic — measurement protocol and results entry

## Baseline regime

The recorded ~23 s figure is **debug build**, standalone
`grus-eda power`, picorv32, zero-wire parasitics, no annotation —
reproduce it exactly (same machine, sequential runs, nothing else
heavy running):

```sh
cargo build -p grus-eda   # debug → target/debug/grus-eda
PDK="$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd"
/usr/bin/time -l target/debug/grus-eda power \
  --lib  "$PDK/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
  --tlef "$PDK/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef  "$PDK/lef/sky130_fd_sc_hd.lef" \
  --def  tests/designs/picorv32/picorv32.placed.def \
  --sdc  tests/designs/picorv32/picorv32.sdc
```

`picorv32.placed.def` is gitignored — present in this worktree; if a
fresh worktree lacks it, `tests/designs/picorv32/generate_ref.sh`
regenerates (loud-fail, never skip).

Isolate the cyclic phase two ways:

- `GRUS_PHASE_TIMING=1` → stderr `phase power.activity.resolve` line
  (covers table builds + seeds + Kahn + cyclic + labeling; cyclic
  dominates on picorv32 — the profile run quantifies the split).
- The ephemeral profile patch prints `cyclic_fixed_point` wall
  directly ([`profile.md`](profile.md)) — use it for the before/after
  *phase* number; the committed `timing::phase` scope (if added —
  see steps) gives the durable `power.activity.cyclic` key.

## Before/after runs

1. **Before**: parent commit, debug build, REPS=3 sequential picorv32
   runs + gcd run; record wall ms (stdout `(X ms)` — covers
   slews+`estimate_power`), `power.activity.resolve` phase ms, and
   the profile patch's cyclic wall.
2. **After**: implementation tree, same commands, same session
   discipline. Report median (min–max).
3. **Diagnostic**: `cargo test -p grus-eda-core --test irdrop
   test_n7_power_decomposition -- --nocapture` before/after if
   feasible (debug, ~41.5 s baseline — expect the picorv32 share to
   collapse); record eval/sweep/unconverged counts.

## Bit-identity checks (run alongside)

- `grus-eda power --json` on picorv32 + gcd placed DEFs, before vs
  after binaries → `cmp` must be clean (the JSON carries no wall
  time; identical bytes = identical report incl. diagnostics).
- Same `--json` `cmp` on the four microbench DEFs
  (`tests/designs/microbench/{mb,mbw,mba,mbs}.def` + their `.sdc`)
  if CLI-runnable — cheap extra evidence.
- `cyclic_unconverged` before/after: picorv32 **5922**, gcd **0** —
  asserted via the JSON diagnostics (and `cmp` covers it).

## `docs/results.md` entry skeleton

```
### 2026-12-XX — perf-activity-cyclic: compiled activity evaluators (v0.18.4)

Profile (ephemeral counters, debug, this machine — patch reverted):
- picorv32 cyclic phase: <sweeps> sweeps, <evals_total> evals
  (<comb>% comb / <seq>% seq), changes/sweep <first>→<last>
  (decay curve summary), dirty_next/live mean <x> over last 100
  sweeps, level-width median <w>
- gcd: <sweeps> sweeps, <evals> evals (34-sweep control)
- naive-worklist reference: >262k evals on gcd (recorded, activity.rs
  ~L618) — not re-measured

Mechanism: <O1 only | O1+O2 | O1+O3> — <one-line what shipped>.

**Wall before/after** — debug, same machine, sequential:
| run | before | after | speedup |
| picorv32 power (wall) | … | … | … |
| picorv32 power.activity.resolve | … | … | … |
| picorv32 cyclic phase | ~23 s | … | … |
| gcd power (wall) | … | … | … |

**Equivalence**: `power --json` cmp-clean picorv32/gcd (+microbench
set); cyclic_unconverged 5922/0 identical; `cargo test --workspace
--profile verify` (<n>), clippy -D warnings clean; fail-proof —
<mutation> → <test> red → restored.

**Residual**: the −17.4% picorv32 inst_feed_total_w overshoot is
UNCHANGED (iterates frozen at the 512-sweep cap — accuracy residual,
separate named issue); the runtime follow-up is retired/re-stated at
<new bound>.

**What was run**: …
```

## `docs/roadmap.md` / `docs/status.md` updates

- roadmap N8 perf list: mark `perf-activity-cyclic` done with the
  achieved numbers; re-state what remains dominant in `power`
  (`sta.slew.*`/`power.slews` per the phase tables).
- roadmap item-3 / status.md N7 row: the *runtime* follow-up retires;
  the −17.4% cyclic fixed-point overshoot stays a named residual
  (re-stated: unchanged by this ticket, iterates bit-identical).
- status.md `Last updated` line per convention.
