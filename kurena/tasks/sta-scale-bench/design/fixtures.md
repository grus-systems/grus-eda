# sta-scale-bench — fixture family

`tests/designs/latchscale/` — a parameterized family of latch-dominated,
feed-forward netlists at ≥3 sizes (~1k → ~50k+ cells target).

> **As landed (6951c06, Path A)**: yosys synthesis via LibreLane
> 3.0.16 `Yosys.Synthesis` → `grus-eda floorplan` + `grus-eda place`.
> Achieved sizes: s1 64×8 = 1,109 cells / 512 latches; s2 128×16 =
> 4,608 / 2,048; s3 256×32 = 18,773 / 8,192; s4 512×64 = 76,032 /
> 32,768 — s4 exceeded the ~50k target. Two landed divergences from
> this plan: (a) s4's top instantiates `latchpipe` as 256 `W=2`
> instances (`gen_top.py`'s `inst_w` arg) because a single 512-lane
> instance never leaves the yosys AST frontend (generate unrolling
> superlinear per module); (b) only `latchscale_s1.placed.def`
> (358 KB) is committed — s2's DEF is 1.5 MB and s3/s4 larger, all
> gitignored per the <1 MB policy. s4 placement ended at the
> iteration limit (`final_overflow=0.0992`, all cells placed) —
> immaterial to STA, stated in results.md. Per-size census:
> `latchscale.counts.txt`.

## Topology

**Latch pipeline array**: `W` independent lanes × `D` feed-forward
stages.

- Stage `s` of lane `l`: one latch whose `D` is driven by a small comb
  cone over stage `s-1`'s `Q` (lane `l`). Stage 0's `D` comes from input
  port `in<l>` (optionally through one comb gate for input-side depth).
- Last stage's `Q` drives output port `out<l>` directly (no output
  reduction tree — keeps port count = `W`, honest and simple).
- `clk` port fans to every latch's clock/enable pin (`GATE`/`GATE_N`),
  optionally through a small buffer chain per lane-group so the clock
  net is not a single ideal star — realistic fanout, still one domain.
- Optional `rst`-style async pin is **out of scope**: `dlrt*`/`dlrb*`
  recovery/removal arcs add endpoint classes we don't need for a scale
  bound; keep the family `dlxtp`/`dlxtn`-class + `dlxb*` only if the
  synthesis mix produces them naturally (record actual counts).

**Why feed-forward only**: a latch `Q → comb → same-or-earlier-stage D`
cycle makes `topological_levels` bail `combinational loop`
(`analysis.rs` ~line 1838; recorded restriction in `docs/status.md`).
Lanes must not wrap; cross-lane edges only go stage `s → s+1` (or are
omitted). The generator asserts acyclicity by construction — document
this constraint in the fixture README entry so nobody "improves" the
topology into a ring later.

**Lattice shape**: prefer wide-and-shallow over deep-and-narrow where
sizes allow — `eval_sta` parallelizes levels with `len() >= 32`
(`analysis.rs` ~line 3589), so `W` large enough to make levels ≥32 also
exercises the `par_iter` path like real designs do. Record `W`, `D`,
comb-per-stage per size in the counts file.

## Cell mix

- Latches: `sky130_fd_sc_hd__dlxtp_1` / `dlxtn_1` primarily; alternate
  polarity by `(lane + stage) % 2` or by stage parity so both
  open-edge polarities are exercised. If the synthesis path yields
  `dlxb*`/`dlrt*`/`dlrb*` too, keep them (they're real latch-class
  cells) and record the census.
- Comb: `xor2_1`, `and2_1`, `or2_1`, `buf_1`, `inv_1`, `mux2_1` mix,
  1–3 gates per inter-stage hop. Latch share target ≥ ~40 % of cells —
  "latch-dominated" means latches are the plurality of cell types and
  ~all sequential elements (no `dfxtp` unless synthesis inserts them;
  record honestly).
- No `dfxtp`/`dfrtp` in the DEF-generator path (keeps the family pure);
  if synthesis emits flops for boundary logic, that's fine — record.

## Sizes

Targets (achieved counts recorded, not assumed):

| size | target cells | notes |
|---|---|---|
| s1 | ~1k | smoke size; committed DEF |
| s2 | ~4k | committed DEF if <1 MB |
| s3 | ~16k | gitignored, regenerate |
| s4 | ~50k+ | gitignored, regenerate; cap at what generation allows |

Cell estimate ≈ `W*D*(1 + comb_per_stage)`; pick `(W, D)` per size to
hit targets. If synthesis can't reach ~50k, use the largest achievable
and say what blocked it (spec hard constraint — never pad with non-latch
cells to fake the ratio).

## DEF provenance — two paths, probe decides

### Path A (preferred): yosys synthesis

RTL: parameterized `latchpipe.v` — `always_latch` per bit inside
`generate` loops (or a structural always block per lane; `always_latch`
inference must survive `proc`). Comb cones as `assign`/`always_comb`
expressions. Synthesis recipe mirrors `generate_ref.sh` but stops at
yosys: inside `ghcr.io/librelane/librelane:3.0.16`, run `yosys` with
`read_verilog` → `synth -top <m>` (or the minimal `proc; opt; memory;
techmap; opt; abc -liberty <lib>; opt` sequence the flow uses) →
`write_json <size>.synth.json` + `write_verilog` for inspection.

Then host-side: `grus-eda floorplan --json <size>.synth.json --out
<size>.floorplan.def` (auto utilization) → `grus-eda place --def
<size>.floorplan.def --out-def <size>.placed.def`. Both are our own
tools — placement provenance is "our legalized placement", stated in
README/results.

### Path B (fallback): scripted DEF generator

`gen_def.py` (Python, precedent: `tests/designs/guide_islands.py`)
emits DEF directly — `latch_borrow.def`/`mb.def` are the syntax
templates (DIEAREA, ROW `unithd` sites, `COMPONENTS … + PLACED (x y) N`,
`PINS … + PLACED`, `NETS`; no power nets needed, minimal TRACKS).
Grid placement: row-major fill of `unithd` sites (site pitch 460 dbu ×
2720 dbu row pitch per `latch_borrow.def`), die sized to fit. This is
deterministic, fast, container-free, and gives exact counts — but it
is **generated, not synthesized**; README + results.md must say so.

### Probe (gate for Path A)

Before committing to sizes: synthesize the smallest RTL in the
container, then check the emitted cell types — `stat` in yosys or grep
`write_verilog` output for `dlxt|dlxb|dlrt|dlrb`. Pass = real latch
cells present and no wholesale `$dlatch`→FF conversion. If `$dlatch`
cells survive unmapped or map to something our DEF/verilog readers
can't consume, record the exact blocker and go Path B. Do not iterate
long on yosys flags — one bounded probe, then decide.

## SDC

One `latchscale.sdc` for all sizes (wildcard selectors make it
size-agnostic as long as port names follow `in<l>`/`out<l>`/`clk`
patterns), modeled on `gcd.sdc`:

```
create_clock -name core_clk -period <T> [get_ports clk]
set_input_delay <d> -clock core_clk [all_inputs -no_clocks]
set_output_delay <d> -clock core_clk [all_outputs]
set_input_transition 0.15 [all_inputs]
set_load 0.05 [all_outputs]
```

- Period `T`: start at 5.0 ns (gcd parity). If run shows mass
  unreached/skipped endpoints, loosen IO delays; if slack is trivially
  huge everywhere, tighten toward ~2 ns so latch-D arrivals land inside
  transparent windows (borrowing actually exercised, not just present).
  Record the chosen values and why.
- No `set_propagated_clock` for the primary leg (keeps the
  `sta.prepare.clock.*` block minimal); an optional propagated-clock
  leg on s1 only if cheap — not required by acceptance.
- No exceptions / multicycle / clock groups — keeps
  `run_sta_partitioned` at exactly 1 eval class (that IS the
  borrowing-iteration evidence: `sta.eval.walk x1`).

## Counts recording

`latchscale.counts.txt` (committed, tiny) — one line per size:

```
<size> cells=<n> latches=<n> comb=<n> nets=<n> endpoints=<n> src=<pathA|pathB>
```

- `cells`/`nets`: DEF `COMPONENTS`/`NETS` headers (or generator census,
  cross-checked).
- `latches`: component-type census of `dlxt*|dlxb*|dlrt*|dlrb*|lpflow*`
  in the DEF.
- `endpoints`: from the `sta` stdout `endpoints=` field of the measured
  run (fill after measurement; the file may be updated by the
  measurement step — that's fine, it's a record not a golden).
- Regeneration: `tests/designs/latchscale/generate.sh` (or `.py`)
  documents both paths; committed small DEFs must be byte-reproducible
  by the script (prove-it-fail rule — rerun and `git diff`).

## Git / size policy

- Commit: `latchscale.sdc`, generator script(s), `latchscale.counts.txt`,
  `latchscale_s1.def` (+ `s2` if <1 MB), `generate.sh`.
- Gitignore: `latchscale_s3.def`, `latchscale_s4.def`, `*.synth.{v,json}`,
  `*.floorplan.def`, `runs/` — follow the per-file pattern already in
  `.gitignore` (e.g. `tests/designs/picorv32/picorv32.placed.def`).
- `tests/designs/README.md` gains a `latchscale` section: provenance
  (synthesized vs generated — whichever landed), license note (cells are
  PDK, structure is ours — no external design), regeneration command.
  This is a hard rule, not optional.
