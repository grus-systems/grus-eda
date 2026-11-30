# sta-latch-parasitic — OpenSTA probes & unknowns

Everything below is measured inside `ghcr.io/librelane/librelane:3.0.16`
(`openroad -no_init` Tcl, the `sta_clocks/probe.sh` /
`check_arcs/probe_*.txt` precedent). Probe transcripts are NOT committed
unless a finding needs pinning; the golden JSON is the committed record.

## P1 — `read_spef` on the hand-written file

Before writing the full SPEF, probe acceptance on a minimal file:

- Bare port-name nodes (`d0`, `clk`) in `*CAP`/`*RES` — accepted, or does
  OpenSTA need `*P <port> I` in `*CONN`? (`gcd.rcx.spef` has `*P` lines;
  `resistor_loop/edge.spef` has no ports at all.) Include `*P`/`*I` CONN
  lines regardless — they cost nothing.
- `net:idx` internal-node naming — confirmed convention
  (`docs/e3-sta.md` E3.3: bare `n1`-style names get `STA-1656` drops).
- `*D_NET` header total — informational or validated? Watch for
  warnings; set header = sum of listed caps.
- **Coupling caps**: does OpenSTA's delay move match our measured rule
  (full value on first node + half on second node in its owning net)?
  Evidence exists on `gcd.rcx.spef` (0 failing fields, results.md
  2026-11-15 ticket 14) but that was extractor output; confirm on the
  fixture's literal-name file. If OpenSTA ignores or double-grounds
  coupling differently, the `spef` mode diverges — that is a named
  residual or a reader fix, decided by the numbers, not by tuning.

## P2 — `dlclkp` reporting surface on this fixture

- `find_timing_paths` endpoint set: expect `u_icg/GATE` (setup/hold
  check, `clock_gate` golden proves the shape) plus every latch `D`,
  latch `RESET_B`, FF `D`, output port.
- `report_pulse_width_checks`: does OpenSTA emit rows for `u_icg/CLK`
  and each latch `GATE`/`GATE_N` `min_pulse_width` arc? Count them —
  this decides whether `pulse_width` stays in the golden (default: yes).
- `cell_driven_clock_nets` analogue: under `set_propagated_clock`,
  `gclk_net` must propagate through `u_icg` CLK→GCLK — downstream latch
  enables see the ICG delay + slew. The golden comparison on pipe-A
  endpoints is the proof; no separate probe needed beyond eyeballing
  `report_checks -path_delay max -endpoint u_la0/D` startpoint/capture.

## P3 — Borrow-window sizing (iterative, before golden)

With the DEF+SDC drafted (SPEF optional for this probe — zero-wire
first):

```
report_checks -path_delay max -endpoint <each u_l*/D>
```

Goal slack distribution: majority small-positive (inside window),
1–3 negative (past cap). Knobs, in order: clock period → comb depth per
stage → `set_input_delay` stagger → SPEF R/C. Record the final period
and the arrival-vs-window fractions in `docs/results.md`.

## P4 — Through-latch `dly` clamp (the named risk)

`docs/path-delays.md` §5: "the `D -> Q` borrow cap clamps `dly_max`
through the same absolute-time window as `arrival_max`… a through-latch
launch feeds a launch-edge-relative `dly` into the absolute window;
whether OpenSTA re-bases before clamping is unverified. The fixture has
no latch-Q -> latch-D chain."

This fixture HAS latch-Q→latch-D chains. After the first golden run,
diff ours vs OpenSTA per endpoint. If the pipe-interior latch-D endpoints
(the ones whose launch is a through-latch open-edge launch) diverge while
port-launched ones match, that is the predicted gap surfacing — per the
spec it is a bug report: fix the re-basing or name the divergence with
per-endpoint numbers in `docs/results.md`. Do not reshape the fixture to
avoid it.

## P5 — Borrow/iteration cost measurement (not a correctness probe)

After tests pass:

```
GRUS_PHASE_TIMING=1 cargo run --release -p grus-eda -- sta \
  --lib <tt_025C_1v80.lib> --tlef <nom.tlef> --lef <sky130_fd_sc_hd.lef> \
  --def latch_parasitic.def --sdc propagated.sdc \
  --spef latch_parasitic.spef --json /tmp/lp.json
```

Record: total wall ms, `sta.eval.walk` phase count (expect `x1` —
`eval_sta` runs once; borrowing is inline in the levelized walk, there
is no latch-D re-convergence iteration; latch `D -> Q` cycles are
rejected outright). Also record latch count / latch-D endpoint count
from the golden as the "borrow-active" census. This feeds
`sta-scale-bench`.
