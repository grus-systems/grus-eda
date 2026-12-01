# sta-latch-parasitic — OpenSTA probes & unknowns (revision 2: outcomes recorded)

Everything below was measured inside `ghcr.io/librelane/librelane:3.0.16`
(`openroad -no_init` Tcl) and on our side via the `sta` CLI / tests.
Probe transcripts are NOT committed; the golden JSON is the committed
record. All probes below are **resolved** — this file now records the
outcomes the first pass produced.

## P1 — `read_spef` on the hand-written file — RESOLVED

- Bare port-name nodes (`d0`, `clk`, `d_la3`, `y_*`) in `*CAP`/`*RES`
  accepted as-is; `*P <port> I` CONN lines included anyway.
- `net:idx` internal-node naming worked; no `STA-1656` drops.
- `*D_NET` header totals set to the sum of listed caps; no SPEF
  warnings from OpenSTA.
- **Coupling caps**: OpenSTA applies the measured rule (full value on
  the first node + half on the second node in its owning net) on this
  literal-name file too — the `spef` mode golden moved exactly as
  predicted. Coupling-dominated net: `d_la3` (`k d_la3:0 gclk_net:0
  0.1 pF`).

## P2 — `dlclkp` reporting surface — RESOLVED

- `u_icg/GATE` is an endpoint (enable check timed through `en_net`);
  CLK→GCLK propagates under `set_propagated_clock` — all pipe-A latch
  `GATE`/`GATE_N` pins sit on `gclk_net` and their endpoints match
  OpenSTA where the launch is not residual.
- `report_pulse_width_checks`: OpenSTA emits **21 rows**; we emit
  **22** (one extra `min_pulse_width` arc reaches a check OpenSTA does
  not report). Under SPEF the propagated gated clock's slew also reads
  ~2x `required_ns` on `u_fa*/CLK` rows. `pulse_width` stays in the
  golden; the row-count/slew divergences are part of the named
  residual (ignored strict tests own that family).
- `recognized_check_arcs` on our side: `{Clear: 3, Preset: 1,
  MinPulseWidth: 3}` both modes — deferred arcs OpenSTA does not row
  either; asserted exactly in the dedicated test.

## P3 — Borrow-window sizing — RESOLVED (final numbers)

Final `propagated.sdc`: `create_clock -period 3.4` (half-window
1.7 ns), staggered `set_input_delay` 0.4/0.7/1.1 ns on `d_a0`/`d_c0`/
`d_b0`, clock latency 1.0/0.2, transition 0.1, uncertainty 0.1,
propagated.

OpenSTA golden latch-D census (`u_l*/D`, 13 endpoints), **identical
shape in both modes**: 5 borrow-saturated (`max_slack == 0`:
`u_lb0`, `u_lb2`, `u_lc0`, `u_lc2`, `u_lc3`), 2 past the cap
(`u_la3/D` −0.695, `u_lc4/D` −0.476 spef; `u_lc4/D` −0.311 is the
zero-wire WNS), 6 positive. These fractions are recorded in
`docs/results.md` per the review.

## P4 — Through-latch `dly` clamp / borrow-launch propagation — RESOLVED AS NAMED RESIDUAL

The predicted gap surfaced exactly where expected: pipe-interior
latch-D endpoints whose launch is a latch-Q open-edge launch
(`u_la2/D`, `u_la3/D`, `u_lb3/D`, `u_lc4/D`) and every latch-Q-fed FF
endpoint (`u_fa0/u_fa1/u_fb0/u_ffn`) arrive systematically ~2x late on
our side (e.g. `u_la3/D` ours 4.25 vs ref 2.13 zero-wire). Root cause
named: the `D -> Q` borrow edge emits
`min(D_arr, open + pulse − unc − setup) + clk2q` — one arrival extreme
clamped to one window — while OpenSTA scores each startpoint path
against its own "time given to startpoint" budget; `PinTimingState`
keeps only `arrival_{max,min}` per polarity so intermediate-window
launch events are invisible. **Human review accepted this residual
and filed a follow-up spec** (per-launch-event arrival state); the
strict tests stay `#[ignore]`d and the new golden-subset gate guards
the agreeing endpoints (api.md §3). Do NOT reshape the fixture.

Endpoint-check side note: the same fixture exposed that latch setup
was evaluated only at `arrival_max`; `eval_setup` now also scores
`arrival_min` for latch checks, which fixed `u_lb2/D`/`u_lc3/D` max
rows to match OpenSTA exactly. The remaining `eval_setup` low — the
min-arrival call reusing `late_time` at `slew_max` — is api.md §4
(fix-or-name).

## P5 — Borrow/iteration cost — RESOLVED

```
GRUS_PHASE_TIMING=1 cargo run --release -p grus-eda -- sta \
  --lib <tt_025C_1v80.lib> --tlef <nom.tlef> --lef <sky130_fd_sc_hd.lef> \
  --def latch_parasitic.def --sdc propagated.sdc \
  --spef latch_parasitic.spef --json /tmp/lp.json
```

Debug-build preview (re-measure on `--release` for results.md):
`sta.eval.walk` **x1** both modes (0.09 ms zero-wire, 3.47 ms spef) —
no latch-D re-convergence iteration exists; borrowing is inline in
the levelized walk and `D -> Q` cycles are rejected outright. Wall
time, census and coupling deltas recorded in `docs/results.md`.
