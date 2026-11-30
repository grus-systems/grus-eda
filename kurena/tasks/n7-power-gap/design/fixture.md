# n7-power-gap — `mbs` fixture: sequential-cone propagation semantics

`mba` isolates OpenSTA's propagation mechanisms on feedforward cones and
autonomous feedback; it never contained a **grounded** sequential loop —
the case the real-design gap lives in. `mbs` ("microbench sequential")
adds exactly that, one mechanism per cone, plus the unknown-controls.
Every rule in propagation.md is pinned by a measured per-pin value here.

## Design contents (`tests/designs/microbench/mbs.def`)

Sky130 `sky130_fd_sc_hd` cells, same DEF/SDC style as `mba` (single
`clk` port, period 20 ns; `mbs_p40.sdc` carries the 40 ns variant inline
like `mba_p40.sdc` — committed, not generated). Flops are `dfxtp_1`;
comb cells `xor2_1`, `and2_1`, `inv_1`, `buf_1`. No combinational loops —
our `parse_def` levelizer rejects them (measured; OpenSTA's ring behavior
is therefore untestable here and unneeded).

| cone | structure | OpenSTA `s_none` result (measured) | pins what |
|---|---|---|---|
| `u_f0` grounded xor | `D = a XOR Q0` (`u_xg`) | `Q = 5.0e7/0.5 propagated`, `D-net = 5.5e7/0.5` | cyclic resolve + `f_clk` clip (5.5e7 → 5.0e7) |
| `u_f1` grounded and | `D = a AND Q1` (`u_ag`) | `Q = 0/0 propagated`, whole cone `propagated` | converged-to-zero ≠ unknown; propagation continues through `{0,0}` |
| `u_f2` toggle | `D = !Q2` (`u_ti` inv) | `Q`, `D`, inv pins all `unknown` | autonomous/non-convergent → unknown |
| `u_f3` P=0.25 tap | `D = a AND Q0` (`u_xh`, one-way off f0's loop) | `Q = 2.75e7/0.25 propagated` | `P_Q = P_D`; unclipped verbatim `d`; downstream-of-cycle resolution |
| `u_f4`/`u_f5` mutual xor | `D4 = a XOR Q5`, `D5 = a XOR Q4` | both `Q = 5.0e7/0.5 propagated` | multi-flop loop convergence + clip |
| `u_fw`/`u_fc` mutual direct | `D_fw = Q_fc`, `D_fc = Q_fw` (Q→D nets, no comb, no input) | both `unknown` | ungrounded sequential cone → unknown even though trivially "converged" |
| `u_fb` buf loop | `D = buf(Q)` | `unknown` | same, through a comb buffer |

Ports: `clk`, `a` inputs; `qg qa qt q3 q4 q5 qw qb` outputs (output ports
carry no activity — they exist for `report_power`/net naming parity with
`mba`).

**Deliberately absent**: a `P ≠ 0.5` *clipped* case — attempts to build
one (nand/or feedback variants) either collapse to `P ∈ {0, 1}` or stay
under `f_clk`; the clip formula `min(d_D, f_clk)` is measured unclipped
at `P = 0.25` and clipped at `P = 0.5` across two periods, which is the
honest coverage. If implementation finds a counterexample the fixture
grows; until then the residual is named in docs.

## Probe script — `generate_seqcone_ref.sh`

Committed container script in the `generate_activity_ref.sh` pattern:
`ghcr.io/librelane/librelane:3.0.16`, `openroad -no_init -no_splash`,
Tcl written to files (never stdin — `!` history expansion). Sessions:

- `s_none` — no annotation (the regime the irdrop gate uses).
- `s_p40` — same DEF, `mbs_p40.sdc` (period 40 ns): pins the clip's
  `f_clk` scaling (measured: clip 2.5e7, seed 2.5e6) and the input
  seed's `f_clk/10` scaling.

Per session emit, parsed from tool output only:

- `report_activity_annotation` split line.
- Per-pin `get_property <pin> activity` for every cell pin and the
  input/output ports that resolve — density, `P(1)`, source label —
  into `mbs.activity.reference.json` under `sessions.<sess>.activity`,
  same schema as `mba.activity.reference.json`.
- `report_power -digits 6` group table → `sessions.<sess>.power_groups`.
- `s_none` filtered stdout committed as `mbs.none.openroad.txt`
  (labelled transcript, same convention as `mba.none.openroad.txt`).

Every committed number must regenerate byte-identically from the script
(AGENTS.md §7 rule 1): rerun before commit, `git diff` clean.

## Golden test — `power.rs::tests`

`test_seqcone_activity_mbs_matches_opensta`, modelled on
`test_activity_defaults_mba_matches_opensta`:

- Load `mbs.def`/`mbs.sdc`/`mbs_p40.sdc`, run `resolve_activity` with
  `ActivityOverrides::default()` for `s_none`, and with the p40 SDC for
  `s_p40`.
- Map golden pins → nets exactly like the mba test (`pin_net`/`pin_obj`
  builders are reusable logic — factor or copy per convention).
- Assert per-pin `{density, prob, source}` against the golden with the
  same strictness the mba test uses for `propagated`/`unknown` pins
  (exact or documented-epsilon — decide from the first real diff; the
  probe values are exact decimals like `5.00000e+07`).
- Assert `origin_counts` per session.
- Assert `report_power` group totals vs `power_groups` within the
  documented microbench tolerances (~0.4 % total / ~2 % groups — tighten
  only if the run earns it).
- The test **fails before the fix** (whole cone `unknown`) and passes
  after — that is the point; it lands in the same commit as the
  implementation.

## Non-regression contract

`mb`, `mbw`, `mba` goldens must not move: the change only touches
`Default`-origin cyclic leftovers, and the `min(d_D, f_clk)` clip is
inert wherever `d_D ≤ f_clk` (all mba values). The existing tests are
the guard — no tolerance edits allowed.
