# Manual audit — required scope and record format

The lexical scan finds tokens; it cannot see structural assumptions
with no sky130 string (layer *indices*, ordering conventions,
calibrated heuristics). The spec requires auditing each area below
and recording **either a row-backed finding or an explicit
no-finding statement**. Findings land in `pdk_assumption_rows.json`
(mostly `match`-less audit rows → `audit_only_rows`) and are
summarized in `docs/pdk-portability.md` and `design/census.md`.

For every area record: files read, what was checked, outcome
(`finding: <row-id>` or `no-finding: <one-line reason>`), and the
evidence (line/symbol). Do not claim coverage for code you did not
read — name the files actually opened.

## Required areas

### 1. LEF/tech-db readers — `readers/lef.rs`, `tech_db.rs`

Check: site selection policy (the `unithd` override at lef.rs:485 —
lexical row exists; also whether first-CORE-site fallback is
sky130-shaped), `UNITS`/`dbu_per_micron` defaults (lef.rs:242-243
`== 0 → 1000`), routing/cut layer ordering and the "index 0 =
local interconnect" convention consumers assume, `TRACKS`/`PITCH`
handling, via-def cut-layer resolution, layer defaults for missing
`SPACING`/`AREA`/antenna fields.

### 2. DRC — `drc/`

Check: every rule table (`width.rs`, `spacing.rs`, `enclosure.rs`,
`area.rs`, `antenna.rs`, `geom.rs`, `report*`) for hardcoded layer
names, cut names, Magic rule ids/names beyond what LEF supplies;
whether absent layers fail loudly or skip silently (known: silent —
row-backed); whether `geom.rs` shape assembly assumes a layer
stack; antenna factor sources (LEF `ANTENNA*` vs constants).

### 3. CTS — `cts/`

Check: `CtsConfig` fields and defaults (lexical rows),
`DUMMY_CANDIDATES` const (lexical row), buffer cell-shape
assumptions in `tree.rs`/`delay.rs` (exactly-one-input/output,
`is_power` INOUT pins, inverting cells excluded from buffers —
delay.rs:20-22), `clkbuf_*`/`clknet_*` naming (TritonCTS convention
— likely false-positive but record the reasoning), clock-root
resolution, `wire_layer: "met2"` use in delay estimation.

### 4. STA — `sta/analysis.rs`, `sta/parasitics.rs` (+ `nldm.rs`,
`dmp.rs`, `sdc.rs` as needed)

Check: `RD_SCALE`/`WIRE_SLEW_FACTOR` (lexical calibration rows);
other fitted constants or magic numbers in the DMP/Elmore path;
`parasitics.rs` layer choices (`LayerId(1)`-style index
assumptions — lexical `met1` hits at 737/968; also which layer
supplies `WireRc` for placement-RC); zero-wire vs placement-RC vs
SPEF model boundaries; any sky130-only validation coupling in
production code (test-region hits don't count).

### 5. Parasitics — covered by 4 (`sta/parasitics.rs`); also check
`congestion/rsmt.rs` RC constants if the audit reaches it.

### 6. PDN — `pdn.rs`, `pdn/mesh.rs`, `pdn/solve.rs`

Check: first-routing-layer conventions (solve.rs:86-88 "first
routing-layer name (sky130 `li1`)" — PDNSim map convention), rail/
stripe layer naming, via-stack traversal assumptions, mesh
resistance/capacitance sources (LEF `RESISTANCE`/`CAPACITANCE` vs
constants).

### 7. Floorplan / placement / congestion

- `floorplan.rs`: site/row assumptions — does it consume
  `tech_db.site_*`/DEF `ROW` or hardcode geometry?
- `placement/` (`legalize.rs`, `density.rs`, `nesterov.rs`,
  `wirelength.rs`, `mod.rs`): site-width/height usage, row
  snapping, any layer or site-name literals (lexical hits there are
  test-region — verify).
- `congestion/` (`gcell.rs`, `guide.rs`, `route.rs`, `rsmt.rs`,
  `pdr.rs`, `mod.rs`): the signal-band layer convention
  (`guide.rs:47` `.skip(1)`, `gcell.rs:169` skip-index-0 +
  per-index alphas — manual finding), layer picks in `route.rs`,
  track/pitch assumptions.

### 8. CLI — `crates/grus-eda/src/main.rs`

Check: `about` string (lexical row), PDK/design path discovery
(explicit args vs env vars vs hardcoded defaults — look for
`PDK_ROOT`, `.ciel`, `sky130` path fragments, `libs.ref`), stage
availability assumptions, `site_name` override (already exists —
record as input-driven), any other sky130-flavored defaults in arg
parsing or stage wiring.

## Record format

In `design/census.md` (implement stage) add a "Manual audit"
section: one subsection per area above with the outcome lines.
In `docs/pdk-portability.md` the same findings appear grouped by
blocker/parameter/calibration. Keep the two consistent — census.md
is the detailed record, pdk-portability.md the curated view.
