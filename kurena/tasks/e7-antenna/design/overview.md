# e7-antenna — Overview

E7 antenna ticket. Adds antenna-ratio checking to the DRC subset:
compute OpenROAD `check_antennas`-equivalent PAR/PSR/CAR/CSR ratios on
routed DEFs and report violations, verified against the committed
reference surfaces.

## Feasibility verdict (acceptance item 1 — recorded here, expanded in
`algorithm.md`/`lef.md`)

**Full-fidelity computation is feasible for the sky130 inputs.**

- **TechLEF** (`sky130_fd_sc_hd__nom.tlef`) carries complete layer
  antenna data: `ANTENNAMODEL OXIDE1` +
  `ANTENNADIFFSIDEAREARATIO PWL` on li1/met1–met5,
  `ANTENNADIFFAREARATIO PWL` on mcon/via/via2–via4, plus `THICKNESS`
  on every routing layer (currently unparsed — required for side
  area). No plain ratios, no factors, no CUM*/GATEPLUSDIFF/
  AREAMINUSDIFF/AREADIFFREDUCE, no CUMROUTINGPLUSCUT.
- **Cell LEF** carries per-PIN `ANTENNAGATEAREA` (1314×, input pins)
  and `ANTENNADIFFAREA` (450×, output pins) as unqualified µm²
  scalars; one `CLASS CORE ANTENNACELL` macro. No layer-qualified,
  PARTIAL*, or MAX*CAR forms.
- **DEF** carries everything the checker consumes: per-net wire
  rects (`net_geoms[].wire_rects`), resolved via instances
  (`net_geoms[].vias` + `expand_via`), instance pin→macro-pin→net
  mapping with placement transform — all already in `DesignDb`.
- **Reference algorithm pinned**: the LibreLane `3.0.16` image ships
  `openroad-2026-02-17`; `src/ant/src/AntennaChecker.cc` at commit
  `3193955f` (last change before that build, 2026-01-21) is the
  reference. It is BSD-3 — readable per AGENTS §3, not copyable.
  Its semantics differ from current master (`avoidPinIntersection`
  *subtracts* pin shapes; per-node→per-iterm accumulation) — the
  design targets the pinned revision, verified by reproducing the
  committed counts.

**Chosen computation level**: a faithful port of the pinned
`check_antennas` pipeline for the sky130 LEF subset — per-net
per-layer polygon components (wire+via rects minus pin rects),
pin-probe node attachment with the layer-walk ordering quirks,
per-(iterm, layer) PAR/PSR + cumulative CAR/CSR vs the layer's
diffusion-dependent PWL limits. No net-total approximation: the
committed reports prove per-pin partials diverge within one net
(e.g. `mem_rdata[21]` pins see 0.54–107.10 cumulative on met2).

## What ships

1. **LEF antenna retention** (`tech_db.rs`, `lef.rs`): `THICKNESS`
   per routing layer; per-layer `AntennaRule` (the full classic
   statement set as data); per-pin `PinAntenna` layer-value lists
   (gate/diff/partial/max fields).
2. **`drc::antenna` module**: the checker — geometry assembly per
   net, polygon-component nodes, DSU gate attachment, area/side-area
   accumulation, PAR/PSR/CAR/CSR evaluation, violation report.
   Entry point `check(&DesignDb, &TechDb) -> AntennaReport`, separate
   from `report::run_all` (which stays the 50-rule Magic gate).
3. **CLI/JSON**: `grus-eda drc` prints an antenna section and the
   JSON report gains additive `antenna`/`antenna_error` keys —
   non-fatally: a checker refusal degrades the section to
   "unavailable" (`antenna: null` + stderr warning) while the
   50-rule report, JSON, and exit code are produced unchanged.
4. **Verification**: gates on `gcd.routed.def` (0/0) and
   `picorv32.routed.def` (19 net / 19 pin) joined per-(net, pin,
   layer) to `antenna_per_net` in the committed
   `*.drc.reference.json`; `gcd.drt.ours.routed.def` (0/0) as a
   second DEF; honest `docs/results.md` entry naming every
   approximation; gate posture decided by the measured fidelity.

## Key decisions

- **Pin shapes are subtracted, not added** (pinned semantics):
  `avoidPinIntersection` removes each iterm's PORT rect from the
  layer's polygon set before node extraction — pin metal is not
  antenna area and pin boundaries split wire polygons. Master
  (`addPinShapes`) does the opposite; we follow the pinned build.
- **Literal walk simulation for gate marking.** The DSU walk's
  pop/mark ordering is observable (self-marks vs propagated marks,
  top-layer pins never union — met5 still checked via self-marks).
  We simulate the same iteration order rather than derive an
  equivalent closed form. See `algorithm.md` §walk.
- **`gate_info` accumulation quirk replicated**: per-node
  `iterm_gate_area`/`iterm_diff_area` are NOT summed by
  `NodeInfo::operator+=` — an iterm touching several nodes on one
  layer keeps the *first* node's gate/diff sums while area/side-area
  accumulate. Node order = polygon-set order; we fix ours
  deterministically and record the join risk.
- **Rect-union substrate, not polygons**: nodes are connected
  components of rects under closed-touch. `gtl` point-touch
  splitting vs our merge is a named residual, sized by a census.
- **Antenna is not a Magic rule**: no `magic_per_rule` join, no
  `IMPLEMENTED_RULES` change; `Family`/`Measured` untouched. The
  report is additive.
- **Antenna refusal is non-fatal at the CLI boundary.** `check`
  keeps returning `Result` — unmodeled LEF `ANTENNA*` data or an
  invalid derived stack stays a loud `Err` for library callers
  (the unit tests keep asserting it). But `grus-eda drc` exists to
  produce the 50-rule report: the boundary maps `Err` to a stderr
  `warning:` plus `antenna: null` / `antenna_error` in JSON and an
  "unavailable" line in the text section. Exit-code semantics stay
  driven by the 50 rules alone.

## Baseline semantics (record, don't rediscover)

- `picorv32.drc.reference.json`: OpenROAD `check_antennas -verbose`
  on `picorv32.routed.def` (sha `9f5bf14b…`, generate_ref.sh 5b) =
  **19 net / 19 pin**; `antenna_per_net` carries per-net pin labels
  + `violated_layers`. The violated-layer histogram is **met1 ×11,
  met2 ×4, met3 ×4** — 19 layer entries over 19 nets, exactly one
  violated layer per net (verified against the committed JSON).
- `gcd.drc.reference.json`: **0/0** on `gcd.routed.def`.
- `picorv32.drt.ours.reference.json`: OpenROAD on our routed DEF =
  **115 net / 184 pin** (spec text says 106/152 — stale; the
  committed file is authoritative). The DEF itself is git-ignored
  and absent locally; regeneration is ~46 min — optional stretch
  target, not the gate.
- `gcd.drt.ours.reference.json`: **0/0** on `gcd.drt.ours.routed.def`
  (committed, 180 KB).
- Violated layers in the 115-net surface: met3×85, met2×28, met5×5 —
  met5 violations exist, so top-layer self-marking must work.

## Non-goals

- `repair_antennas` / diode insertion (`checkGates`' repair half,
  `diode_mterm`, `max_diode_count_per_gate`) — check-only.
- Guide-based checking (`haveGuides`/`WireBuilder` fallback) — all
  inputs are detailed-routed DEFs.
- LEF57/58 PROPERTY-style antenna attributes
  (`ANTENNACUMROUTINGPLUSCUT`, `ANTENNAGATEPLUSDIFF`,
  `ANTENNAAREAMINUSDIFF`, `ANTENNAAREADIFFREDUCEPWL`) and pin
  `ANTENNAMODEL` selection — absent from sky130; parser records
  occurrences, checker treats presence as unsupported (named, not
  silent).
- Block/hierarchical pins (`is_block` partial-area path) — no
  `CLASS BLOCK` macros in sky130_fd_sc_hd.
- Magic `magic_only` rules — unchanged taxonomy.

## Doc map

| Doc | Content |
|---|---|
| `lef.md` | LEF antenna grammar: sky130 actuals, full parsed keyword set, unmodeled residuals |
| `model.md` | `TechDb`/`MacroPin`/report data model and invariants |
| `algorithm.md` | Pinned `check_antennas` semantics: nodes, DSU walk, accumulation, checks, counting |
| `tests.md` | Unit + integration + mutation + reference-join inventory |
| `docs.md` | `results.md`/`e7-drc.md`/`status.md`/`roadmap.md` updates, version bump |
| `steps.md` | Ordered implementation steps, commit split, done-when map |

## Files

- `crates/grus-eda-core/src/tech_db.rs`
- `crates/grus-eda-core/src/readers/lef.rs`
- `crates/grus-eda-core/src/drc.rs`
- `crates/grus-eda-core/src/drc/antenna.rs` (new; `drc/antenna/` if it outgrows one file)
- `crates/grus-eda-core/src/drc/union.rs` (reuse `rect_minus`, `union_area`; add perimeter if needed)
- `crates/grus-eda-core/tests/drc.rs` (or new `tests/drc_antenna.rs`)
- `crates/grus-eda/src/main.rs` (drc CLI antenna section + JSON key)
- `docs/e7-drc.md`, `docs/results.md`, `docs/status.md`, `docs/roadmap.md`
- `Cargo.toml` (workspace version bump)
