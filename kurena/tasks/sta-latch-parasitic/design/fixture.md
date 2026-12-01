# sta-latch-parasitic — Fixture spec

Case dir: `tests/designs/sta_edge/latch_parasitic/`. DEF/SDC/SPEF are
hand-written, `sky130_fd_sc_hd` cells only, committed (all < 1 MB).

## 1. `latch_parasitic.def`

Boilerplate copied from `latch_borrow.def`/`clock_gate.def`:
`VERSION 5.8`, `UNITS DISTANCE MICRONS 1000`, `DIEAREA`, four `unithd`
ROWs, `TRACKS` met1/met2. Placement coordinates are arbitrary — the SPEF
carries all parasitics — but keep them plausible (grid spacing like the
existing fixtures).

### Naming convention (load-bearing for the tests)

- Latch instances prefixed `u_l*` (`u_la0`–`u_lc4`): the dedicated
  test counts latch-D endpoints via this prefix.
- FF instances `u_f*`; combinational cells `u_*` anything else.
- Net names: clock `clk`/`clk_trunk`/`gclk_net`, enables `en_net`,
  reset `rst_n`/`rst_b`, data `d*`/`q*`/`n_*`, outputs on `y*`.

### Clock tree

- `clk` port → `u_clkb` `clkbuf_2` → net `clk_trunk`.
- `clk_trunk` sinks: `u_icg/CLK` (`dlclkp_1`), all pipe-B latch
  `GATE`/`GATE_N` pins, ungated FF `CLK` pins.
- `u_icg/GCLK` → net `gclk_net` → all pipe-A latch `GATE`/`GATE_N`
  pins (+ optionally one FF `CLK` for a gated/ungated endpoint pair).
- `u_icg/GATE` ← net `en_net` ← `en` port through `u_enbuf` `buf_2`
  (a real arrival path into the ICG enable check; `u_icg/M0`
  unconnected — `clock_gate.def` precedent).
- Note: `latch_borrow/generate_ref.sh` emits the min-side violation
  count under the key `"latch_borrows"`, which `compare_sta_edge` does
  not read (it reads `setup_violations`/`hold_violations` — the
  `clock_gate`/`min_pulse_width` naming). Emit `hold_violations` so the
  min-side count is actually compared.

### Latch pipes (feed-forward only — no `D -> Q` cycles)

**Pipe A — gated bank, 8 latches (`u_la0`–`u_la3`, `u_lb0`–`u_lb3`),
master/slave alternation.** Two sub-pipes of 4 stages; stage 0 of each
sub-pipe takes a data port, odd stages take the previous latch's `Q`.
`dlxtn_1`/`dlxtp_1` alternating (`GATE_N`/`GATE` on `gclk_net` — pin
names per `latch_borrow.def`). Each stage: driver → 3–5 series
combinational cells (`buf_2`/`inv_2`/`and2_1`/`or2_1`, mix polarities)
→ latch `D`. The chains into `u_la3/D` and `u_lc4/D` are the longest,
so their arrivals land past the borrow cap → small negative slack, so
WNS/TNS/violation counts are nonzero (built `max_slack`: `u_la3/D`
−0.141/−0.695, `u_lc4/D` −0.311/−0.476 zero-wire/spef).

**Pipe B — ungated bank, 5 latches, shape coverage.** On `clk_trunk`:
`t0 dlxtp_1` ← port; `t1 dlxtn_1` ← `t0.Q`; `t2 dlxbn_1` ← `t1.Q`
(`Q`→`t3`, `Q_N`→`u_ffn` `dfxtp_1` `D` — second borrow-arc coverage,
`latch_borrow` uses `dfxtp` sinks for `Q_N` too);
`t3 dlrtp_1` ← `t2.Q`, `RESET_B`←`rst_n`; `t4 dlrbp_1` ← `t3.Q`,
`RESET_B`←`rst_n`, `Q`→`u_fb0` `dfrtn_1` `D` (`RESET_B`←`rst_b`).

**Sinks/outputs.** `u_fa0` `dfxtp_1` ← pipe-A last `Q`; `u_fb0`
`dfrtn_1` ← pipe-B last `Q`; `u_ffn` `dfxtp_1` ← `dlxbn` `Q_N`;
`u_rstbuf` `clkbuf_2` `rst_n`→`rst_b` (mirror `clock_gate.def`).
Output ports `y_a`/`y_b`/`y_c`/`y_n` on the sink `Q`s (built: 4).

Target: 13 latches (built: 5 `dlxtn` + 5 `dlxtp` + `dlxbn` + `dlrtp`
+ `dlrbp`), ≥10 latch-`D` endpoints (`u_l*/D`), ≥2 latch
`RESET_B` endpoints, ≥1 `Q_N` endpoint, 4 FF-`D`, 4 output ports,
1 `u_icg/GATE` check. Total ~60–80 components (built: 80).

### Hard topology rules

- Combinational graph must be acyclic; no latch `Q` may reach its own
  `D` or an earlier pipe stage's `D` (feed-forward only).
- `dlclkp` `M0` unconnected; no `function`-bearing cells on clock nets
  except `u_icg` itself.
- Every `GATE`/`GATE_N`/`CLK`/`RESET_B` pin name must match the Liberty
  cell exactly (check `latch_borrow.def` netlist lines for the
  `dlxb*`/`dlrt*`/`dlrb*` pin spellings before writing).

## 2. `propagated.sdc`

One file, modeled on `clock_gate/propagated.sdc` + per-port delays from
`latch_borrow/latch.sdc`:

```
create_clock -name core_clk -period <T> [get_ports clk]
set_clock_latency 1.0 [get_clocks core_clk]
set_clock_latency -source 0.2 [get_clocks core_clk]
set_clock_transition 0.1 [get_clocks core_clk]
set_clock_uncertainty 0.1 [get_clocks core_clk]
set_propagated_clock [get_clocks core_clk]
set_input_delay <staggered> -clock core_clk [get_ports d*]   # per port
set_input_delay <v> -clock core_clk [get_ports en] [get_ports rst_n]
set_output_delay <v> -clock core_clk [all_outputs]
set_input_transition 0.15 [all_inputs]
set_load 0.05 [all_outputs]
```

- Final `T = 3.4` ns (half-window 1.7 ns) — tuned from the initial 4.0
  via OpenSTA `report_checks -path_delay max -endpoint <pin>` probes
  until latch-D arrivals spanned the window (built census: 5 saturated
  / 2 past cap / 6 positive of 13, both modes).
- **No** `set_false_path`/`set_max_delay`/`set_min_delay`/exceptions —
  keeps `run_sta_detail` on the single `eval_sta` pass (one eval, no
  partition), which is what the iteration-count record reports.
- Stagger `set_input_delay` across data ports (built: 0.4/0.7/1.1 ns
  on `d_a0`/`d_c0`/`d_b0`, 0.8 `en`, 0.5 `rst_n`) so stage-0 arrivals
  cover different window positions.

## 3. `latch_parasitic.spef`

Hand-written, `resistor_loop/edge.spef` header conventions:

```
*SPEF "ieee 1481-1999"
*DESIGN "latch_parasitic"
*DATE "normalized"
*VENDOR "hand-written fixture"
*PROGRAM "grus-eda tests"
*VERSION "1.0"
*DESIGN_FLOW "NAME_SCOPE LOCAL" "PIN_CAP NONE"
*DIVIDER /
*DELIMITER :
*BUS_DELIMITER []
*T_UNIT 1 NS
*C_UNIT 1 PF
*R_UNIT 1 OHM
*L_UNIT 1 HENRY
```

(No `*NAME_MAP` — literal names, `resistor_loop` precedent.)

### Node naming (load-bearing — OpenSTA resolves `net:node`)

- Cell pin node: `<inst>:<PIN>` e.g. `u_la0:D`, `u_icg:GCLK`.
- Top port node: bare port name e.g. `d0`, `clk`, `y_a`.
- Internal node: `<netname>:<idx>` e.g. `n_a1:0`, `n_a1:1`.
- **Every internal node must appear as a `*RES` endpoint** (resistor
  tree covers all nodes) so coupling-cap second-node ownership is
  unambiguous under the measured rule (resistor endpoints own first,
  file order).

### Per-net template

```
*D_NET <net> <total_cap_pf>
*CONN
*P <port> I            # only for port-driven nets; *I <inst>:<pin> I *D <cell> lines optional but recommended (gcd.rcx.spef shape)
*CAP
1 <node> <cap_pf>                # 3-field ground cap
k <nodeA> <nodeB> <cap_pf>       # 4-field coupling cap
*RES
1 <nodeA> <nodeB> <ohms>
*END
```

- `*D_NET` header total: set to the sum of the net's listed cap values
  (ground + coupling-as-listed); verify OpenSTA emits no SPEF warning —
  if it validates the header, recompute honestly.
- Cover **all** signal nets: `clk`, `clk_trunk`, `gclk_net`, `en_net`,
  `rst_n`, `rst_b`, every `d*`/`q*`/`n_*`/`y*` net. Nets absent from the
  SPEF get zero parasitics — that asymmetry is itself a check.
- Resistors: a few hundred Ω to a few kΩ per segment (sky130 metal
  scale); caps ~0.005–0.05 pF per node. Stage nets sized so wire delay
  is a real but not dominant fraction of stage delay; the borrow-window
  tuning knobs are comb depth + these RC values + `set_input_delay`.

### Designated coupling-dominated net

Pick one latch-D feed net in pipe A (e.g. `n_c`, the last comb stage
into `u_la3/D` or a dedicated `u_lc` stage):

- Small wire: 2–3 resistors ~200–500 Ω, ground caps ~0.005–0.02 pF.
- One coupling entry in its `*CAP` section:
  `k n_c:0 gclk_net:0 <C>` with `C ≈ 0.15–0.4` pF (150–400 fF —
  deliberately dominant vs the ~20 fF wire).
- Effect under the measured rule: `n_c:0` gains the full `C`,
  `gclk_net:0` gains `C/2` in `gclk_net`'s net — the victim's arrival
  moves by ~0.1–0.4 ns depending on driver strength. Tune `C` so the
  ours-SPEF vs ours-zero-wire arrival delta lands well above the
  proof threshold and inside strict tolerance vs OpenSTA.
- **Measured (built fixture)**: `C = 0.1` pF on `d_la3` moves
  `u_la3/D` `max_arr` spef-minus-zero-wire by **+1.227 ns ours /
  +0.624 ns OpenSTA** — larger than the ~0.3 ns estimate because the
  victim is itself a latch-Q borrow-launch endpoint inside the named
  residual (ours ~2x OpenSTA). The nonzero-both-tools proof holds;
  record the actuals, not the estimate.
- The aggressor identity is irrelevant to the delay model (coupling is
  grounded, not switched) — `gclk_net` is chosen because a clock-net
  aggressor is the realistic case.

## 4. `generate_ref.sh`

Hybrid of `latch_borrow/generate_ref.sh` (endpoint/pulse procs, mode
merge) and `min_pulse_width/generate_ref.sh` (mktemp scratch dir —
avoids stale intermediates):

- Same container re-exec preamble (`ghcr.io/librelane/librelane:3.0.16`,
  `PDK_ROOT` mount, `-w` fixture dir).
- `run_sta <sdc> <speb|-> <out>`: read_liberty/tlef/lef identical
  paths; `read_def` the fixture DEF; `read_sdc`; `read_spef` only in
  spef mode; emit `wns_max_ns`/`tns_max_ns`/`wns_min_ns`/`tns_min_ns`/
  `setup_violations`/`hold_violations` (the keys `compare_sta_edge`
  consumes — see the naming note in §1) plus `endpoints` and
  `pulse_width` arrays.
- `collect_endpoints_json` + `collect_pulse_width_json` copied
  verbatim (6-digit `report_pulse_width_checks` parse).
- Modes: `zero_wire` (no `read_spef`), `spef` (`read_spef
  latch_parasitic.spef`), same `propagated.sdc`.
- Merge into `latch_parasitic.reference.json` with `"design":
  "sta_edge_latch_parasitic"` and per-mode objects; intermediates in
  `mktemp -d` with `trap` cleanup.
- Determinism: sorted pin names, `%.6f` formatting — byte-identical
  reruns (CI `generate` job globs `sta_edge/*/generate_ref.sh` and
  asserts clean `git status`).

## 5. `latch_parasitic.reference.json`

Standard `sta.reference.json` endpoint schema per mode + `pulse_width`
array (only if kept — see `api.md` fallback). Estimated size ~50–150
KB — well under the 1 MB commit guideline.
