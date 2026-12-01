# e7-antenna — Tests

Three tiers: parser unit tests, algorithm unit tests on synthetic
fixtures, and reference-join integration tests on the committed
routed DEFs. The 50-rule `lef_expressible` gate and its goldens are
untouched — antenna is a sibling path.

## Parser tests (`readers/lef.rs`, `tech_db.rs`)

1. **TechLEF antenna retention** — fixture LEF with every classic
   statement on routing and cut layers: assert `AntennaRule` fields
   populate, PWL point order preserved, `THICKNESS` lands on
   `RoutingLayer.thickness_dbu`, cut layers get `antenna` too.
2. **Scalar vs PWL** — `ANTENNADIFFAREARATIO 4.0 ;` stores a
   one-point PWL; `getPwlFactor`-equivalent returns the constant.
3. **Pin antenna** — `ANTENNAGATEAREA`/`ANTENNADIFFAREA` unqualified
   and `LAYER`-qualified forms land in `PinAntenna` with correct
   `AntennaLayer` resolution (routing vs cut).
4. **Unmodeled counter** — `ANTENNACUMROUTINGPLUSCUT`,
   `ANTENNAPARTIALMETALAREA`, pin `ANTENNAMODEL`, macro-level
   `ANTENNA*` each increment the skip counter; a fixture asserting
   the counts keeps silent drops impossible.
5. **Round-trip serde** — `TechDb` with antenna fields
   serialize/deserialize losslessly (`#[serde(default)]` keeps old
   caches readable — verify an old-format JSON still loads).

## Algorithm unit tests (`drc/antenna.rs` or `tests/drc_antenna.rs`)

Hand-computed fixtures on a 2–3 layer stack (reuse the `DRC_LEF`/
`DRC_DEF` style of `geom.rs` tests, extended with `THICKNESS` +
antenna rules + pin `ANTENNAGATEAREA`):

6. **Single wire, single gate** — one met1 wire + one input pin:
   PAR/PSR/CAR/CSR hand-verified; violated vs clean thresholds.
7. **Via stack walk** — wire on met1 + via + wire on met2 feeding
   one gate: cut-layer PAR uses `diff_cut_factor`, routing PSR uses
   side area = perimeter × thickness; CAR accumulates routing-only,
   cut CAR cut-only (the two-chain rule — a dedicated test, it is
   the subtlest pinned behavior).
8. **Pin subtraction splits nodes** — wire passing under a pin
   rect becomes two nodes; pin attaches to both; area excludes the
   pin rect.
9. **`gate_info` first-node quirk** — iterm touching two same-layer
   nodes: `iterm_gate_area`/`iterm_diff_area` from the first node
   (component order), `area` summed. Pin an explicit order.
10. **Walk-order attachment** — a pin whose probes span layers
    attaches per the DSU walk, not pure geometry: fixture where a
    lower node must NOT see an upper pin's gate area (and vice
    versa) — encode the expected `gate_info` layer sets.
11. **Top-layer pin** — gate on the top routing layer still
    attaches via node unions (met5-violation analog).
12. **`iterm_diff_area != 0` path** — output iterm sharing a node
    contributes diff area → diff-PWL branch, `diff_metal_reduce`,
    minus/plus factors on a synthetic rule.
13. **PWL evaluation** — interpolation inside segments, constant
    for single-point, last-slope extrapolation past the end,
    empty → default (0 for required, 1.0 for reduce).
14. **Counting** — net violation iff ≥1 pin violation; pin
    violation iff ≥1 layer violation; special/unrouted nets skipped
    (`wire == nullptr` analog: no wire_rects and no vias).
15. **`antenna_per_net` shape** — violating net emits all gate
    iterm `inst/pin` labels (sorted) + union of violated layer
    names; non-violating nets produce no entry.

## Reference-join integration tests

Load via the existing `load(name)` helper pattern; DEFs are
git-ignored so tests read them from `tests/designs/<d>/` and **fail
loudly when absent** (AGENTS §2 — no silent skips):

16. **`gcd.routed.def`** → `antenna::check` = 0 net / 0 pin; empty
    per-net list. Join vs `gcd.drc.reference.json`.
17. **`picorv32.routed.def`** → compare against
    `picorv32.drc.reference.json`: `antenna_violations == 19`,
    `antenna_pin_violations == 19`, and per-net join on
    `(net, inst/pin)` → violated-layer sets vs `antenna_per_net`.
    Tolerance policy: counts must match **exactly** (integers —
    AGENTS lesson 5); per-net sets compared as sets. Any mismatch
    blocks the "correctness gate" claim — fall back to report-only
    and record the delta in `docs/results.md` with root cause.
18. **`gcd.drt.ours.routed.def`** → 0/0 (second DEF surface).
19. **`picorv32.drt.ours.routed.def`** — absent locally; the test
    must fail loudly if missing per AGENTS §2, OR the design marks
    it an optional stretch gated on regenerating the DEF (~46 min
    `generate_drt_ours.sh`). Decide at implementation: prefer the
    loud-fail convention with a documented regeneration command,
    since the committed `picorv32.drt.ours.reference.json`
    (115/184) is the richest comparison surface. If regeneration
    is out of scope for the ticket, the test asserts the file's
    absence is reported, not skipped silently — see `docs.md`.

## Mutation checks (AGENTS lesson 7)

20. Break-one-thing runs during development (not committed as
    tests): disable pin subtraction → counts must move; drop the
    first-node quirk → fixture 9 must fail; swap closed-touch for
    strict overlap → fixture on edge/corner-touching rects must
    fail. Record which mutations were actually run in
    `docs/results.md`.

## Census / residual measurement

21. **Point-touch census** — count same-layer rect pairs that touch
    only at a point/edge vs gtl-merge semantics; if nonzero on the
    reference DEFs, measure whether any lands inside an antenna
    node. Report the number in `docs/e7-drc.md`.
22. **Interior pin-hole census** — pin rects fully interior to a
    wire union (creates polygon holes; gtl vs rect-piece perimeter
    divergence risk). Same reporting.
23. **First-node quirk exposure** — count (iterm, layer) pairs with
    >1 contributing node; if zero on both DEFs the quirk is
    unobservable there (still implemented for fidelity).

## CLI boundary test (`crates/grus-eda/src/main.rs` `mod tests`)

24. **Non-fatal refusal** — `cli_drc_antenna_refusal_still_reports`,
    next to `cli_end_to_end_gcd_flow_and_validation` (same
    `sky130_hd()`/`require()` loud-fail convention):
    - Inputs: real PDK `tlef`/`lef`, committed
      `tests/designs/gcd/gcd.routed.def`, and a temp copy of the
      cell LEF with `ANTENNACUMROUTINGPLUSCUT 1.0 ;` injected at
      macro scope — immediately after a `MACRO <name>` opening
      line, where `is_antenna_keyword` routes it to
      `count_unmodeled_antenna` (`lef.rs` macro-scope else-branch).
    - `run(Cli::try_parse_from(["grus-eda", "drc", "--tlef", …,
      "--lef", …, "--def", …, "--json", …]))` must return `Ok` —
      the refusal must not propagate.
    - The written JSON must have `"antenna": null`,
      `"antenna_error"` containing `ANTENNACUMROUTINGPLUSCUT`, and
      `"rules"` with `IMPLEMENTED_RULES` (50) entries — the
      established report is produced in full.
    - Temp files removed afterwards. The stderr `warning:` line is
      verified manually once and recorded in `docs/results.md`
      (stderr is not captured in-process).
    - The core-level refusal tests are unchanged and keep
      asserting the `Err` contract this boundary catches:
      `antenna_refuses_unmodeled_keywords` (all three LEF scopes),
      `antenna_rejects_cut_above_out_of_range`.

## What is NOT tested

- `repair_antennas`, guide-based checking, LEF57/58 extensions —
  out of scope by design; parser counters cover detection.
- Magic `magic_only` rules — untouched; `test_subset_gate_matches_golden`
  must keep passing unchanged (run it).
