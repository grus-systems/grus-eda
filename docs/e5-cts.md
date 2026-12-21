# E5: Clock-Tree Synthesis — Implementation Spec

E5 tickets 3–4 (`e5-cts-tree` `v0.5.0`, `e5-cts-e2e` `v0.5.1`): build a
depth-balanced buffer tree on every design clock's root net, legalize the
inserted cells only, emit a CTS DEF and a census report — then score that
DEF against the committed TritonCTS goldens end to end. Versioning:
ticket 3 bumped **minor** because it added new public surface (the
`grus-eda cts` subcommand and the `cts` module API); ticket 4 bumped
**patch** — it only added test gates, the host-side `generate_cts_ours.sh`
script, and docs against the already-shipped surface. TritonCTS reference
artifacts for `gcd` and `picorv32` were committed by `e5-cts-ref`; the
`DesignDb` mutation API came from `e5-insert-api`. Ticket 3 asserts the
tree *class* (depth, census, legality, propagated-clock reachability);
ticket 4 adds the strict skew/latency/endpoint comparison — see §6 for its
verdicts.

---

## 1. Done Criteria (ticket 3)

| What | Reference | Done When | Status |
|---|---|---|---|
| `grus-eda cts` end to end | TritonCTS `clock_tree_synthesis` on `gcd.placed.def`, `picorv32.placed.def` | emitted DEF `parse_def` re-reads + `verify_legality` accepts; clock nets decomposed into buffer-driven segments | **met** (`cts::tests::test_cts_def_roundtrip_*`, `cli_cts_parse_and_gcd_e2e`) |
| Depth + buffer census | `<d>.cts.reference.json` | TritonCTS league: depth 2 / single-digit buffers on gcd, ~depth 4 / ~200 on picorv32; never one-buffer-per-sink | **met** (gcd 6 bufs/depth 2, picorv32 230 bufs/depth 4 — see `docs/results.md`) |
| Report JSON | `<d>.cts.reference.json` | emitted per run (`--report`); buffer counts per type, sink count, depth, clock-net HPWL; field names mirror the reference | **met** (schema below) |
| Propagated-clock STA | `<d>.cts.sta.reference.json` | runs in `cargo test` on our CTS DEF; gcd arrival spread + insertion delay recorded as **informational** | **met** (`test_cts_propagated_sta_*`); the strict comparison is ticket 4 (§6) |
| Mutation boundary | — | non-clock components/nets byte-identical in emitted DEF; control-net HPWL unchanged | **met** (`test_cts_untouched_def_identical`) |
| Checks | — | `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings`; fail-proof red/restore recorded | **met** (see `docs/results.md`) |

---

## 2. Algorithm

`crates/grus-core/src/cts/` — `mod.rs` holds `CtsConfig`, `CtsReport`,
`run_cts` and the tests; `tree.rs` holds the constructor.

### 2.1 Clock-root identification (reuses the SDC clock model)

`clock_roots(db, sdc)` resolves each `create_clock` with `port.is_some()`
(design clocks; virtual I/O clocks have no tree) to a root net: the io pin
named `Clock::port` → `pin_nets` → `net_driver`. Same resolution
`sta/analysis.rs` performs when seeding the propagated-clock walk; no second
SDC parse. Two clock rows on the same port deduplicate to one tree. Loud
bails on: missing port, unconnected port pin, driverless net, multi-driver
net, zero resolved roots. A cell-driven root net (internal/generated clock)
is accepted as-is — the tree hangs off the cell's output.

### 2.2 Sink collection

Every non-driver pin on the root net is a sink, snapshotted before any
mutation (never iterate a CSR segment while mutating — the insert-api
lesson). On the committed designs that is exactly the register `CLK` pins
(gcd 35, picorv32 1,597).

### 2.3 Partition — count-equalized median bisection

`partition(loads, max_loads)` with `max_loads = 8` (the TritonCTS load band:
35/5 ≈ 7, 1597/197 ≈ 8.1 on the references):

- `g = ceil(n / max_loads)`; `g <= 1` returns one group.
- Else sort by the coordinate of the bbox's **longer axis** (ties: other
  axis, then `PinId` — fully deterministic) and split so the left
  sub-problem owns `floor(n·⌊g/2⌋/g)` loads; recurse. Result: exactly `g`
  groups, sizes within ±1 pin, each spatially coherent.

Every sink descends exactly `tree_depth` buffers — depth balance by
construction, which is the property that bounds skew (a PD/RSMT backbone
optimizes wirelength instead; rejected for this stage).

### 2.4 Level construction (bottom-up)

```
loads := sinks; loop:
    groups := partition(loads, max_loads)
    for g in groups:
        b := insert_cell("clkbuf_<ctr>_<root>", pick_buffer(g)|root_buf if top)
        m := create_net("clknet_<ctr>_<root>")
        connect_pin(b.out, m)     # connect_pin keeps drivers at index 0
        connect_pin(p, m) for p in g   # auto-disconnects from the old net
        seed b at centroid(g); status stays Unplaced
    if one buffer: connect_pin(b.in, root_net); break   # the tree root
    loads := buffer input pins at their seed positions
```

The fanout uses the mutation primitives directly — `insert_buffer_on_net`'s
all-sinks move cannot express a k-way group split. Naming follows TritonCTS
(`clkbuf_<n>_<root>`, `clknet_<n>_<root>`); a collision on re-run fails
loudly in `insert_cell`/`create_net` — the honest failure for running CTS
on an already-buffered design.

### 2.5 Buffer sizing

`pick_buffer` sizes each group in two steps. Capacitance coverage is
unchanged: it sums the group's sink `cap_nom`s plus `c_pf_per_um ×` group
bbox half-perimeter (met2 RC, the STA placement layer) and requires the
candidate's output-pin Liberty `max_cap` to cover the estimate. NEW in
`cts-drive-strength`: wire *severity* gates drive strength —
`group_wire_tau_ns` computes the group's mean per-branch Elmore delay
(`r′·d_i` charging `c′·d_i/2 + c_pin` about the member centroid, the same
centroid expression `run_cts` seeds buffers at; `kΩ/µm · µm · pF = ns`),
and when it exceeds the level's threshold `root_buf` (`clkbuf_16`) joins
the candidate ladder at the strong end so long segments get strong drive
instead of passing wire RC into arrival-time variance. First covering
candidate wins (strongest → weakest); the fallback is the strongest
*admitted* entry. The top level always takes `root_buf`.

The threshold is level-aware because the two ends of the tree fail
differently. **Leaf** groups (driving sink pins over ~10–30 µm edges)
use a minimal 0.01 ps floor that admits every leaf group carrying real
wire load: leaf-edge delay is driver-R·C_load dominated, so uniform
strong drive is what moves arrival slope — and *mixed* leaf strengths
measurably hurt (a mid-range threshold split jpeg's leaf level
clkbuf_16/clkbuf_8, within-level imbalance pushed the dummy-repair pass
to ~90 dummies, and stdev regressed to 17.8 ps vs 16.7 ps baseline;
variance-probe record in `docs/results/2026-12.md`). **Trunk** groups
use 0.15 ps, calibrated on construction-time severity histograms: every
genuine trunk group on the committed designs clears it (jpeg levels 1–3
at 0.245–7.5 ps, picorv32 levels 1–2 at 0.288–1.46 ps) while short trunk
segments keep the cap rule. Measured outcome: all non-root buffers are
`clkbuf_16` on gcd/picorv32/jpeg — jpeg arrival stdev 16.69 → 13.35 ps,
pin-level slope 0.298 → 0.173 ps/µm; picorv32 stdev 10.01 → 8.76 ps,
spread 42.2 → 35.3 ps (now inside the reference's 36.2 ps). §2.8's
balancing pass still runs but finds no weaker buffers to retarget on
these trees.

**Insertion-latency cost** (`cts-latency-preserve`, measured — no code
change): uniform strong drive is not free. A 2×2 leaf×trunk strength
factorial on the committed probes decomposed the +21 ps (jpeg) / +25 ps
(picorv32) `lat_min` move toward the reference: strong *trunk* buffers
are nearly latency-free (+7.1 / −1.7 ps vs all-weak) while strong
*leaf* inputs — `clkbuf_16` `rise_capacitance` 7.894 fF vs `clkbuf_8`
4.157 fF — load every trunk output they hang from, and the penalty is
non-additive: leaf-strong with weak trunk is the worst configuration
measured (+49.7 / +28.0 ps) because `clkbuf_8` outputs cannot absorb
7.9 fF leaf inputs, while strong trunk drive re-absorbs most of it.
Jpeg's variance win needs *both* levels strong (stdev is trunk-driven,
slope leaf-driven); picorv32's latency recovery needs leaf weak. No
level-uniform geometry gate separates the two designs' leaf groups —
tau and every µm statistic overlap (best separation ~0.28 still mixes
both leaf levels, and mixed leaf is the measured failure mode) — so
the tradeoff is intrinsic on the committed designs and v0.18.27's rule
stands. Full experiment table: `docs/results/2026-12.md`,
cts-latency-preserve entry.

### 2.6 Pin-and-place legalization

`legalize_inserted_only` temporarily marks every non-inserted
`Placed`/`Unplaced` cell `Fixed` (any macro class — `Fixed`/`Cover` are the
only statuses Abacus buckets as row obstacles), seeds `gp_x/gp_y` from
current positions, runs `legalize_placement`, then restores original
statuses even on failure. Only inserted buffers move; pre-existing
component/net lines in the emitted DEF stay byte-identical. OpenROAD's own
CTS displaces neighbors freely — pin-and-place is the acceptance's literal
requirement, not a quality claim; a design too dense for a buffer's group
centroid pushes it to the nearest free gap (named divergence from
TritonCTS's neighborhood shifts).

`legalize_placement` self-verifies under the pinned statuses; `run_cts`
re-runs `verify_legality` on the restored state before reporting.

### 2.7 STA surface change

`sta/analysis.rs`: `run_sta_with_state` is now `pub(crate)` (still
`#[cfg(test)]`) and `PinTimingState.arrival_max`/`arrival_min` are
`pub(crate)` so the cts tests can read propagated clock-pin arrivals on a
re-parsed CTS DEF. No production surface changes.

### 2.8 Post-build latency balancing (`balance_clock_trees`)

§2.3 equalizes buffer *count* per sink, not per-pin RC/arrival — the
`cts-pin-balance` decomposition (`docs/results.md`, 2026-12-01) indicted
the cell-delay term (~28.9 ps of the 34.5 ps picorv32 skew gap), so a
bounded retarget pass runs after the first legalization, before the
census is read back:

- **Measure** — per clock root: `estimate_placement_parasitics` +
  `clock_pin_delays` (`cts/delay.rs`, now production — the same
  propagated-clock walk STA runs, validated bitwise in commit 1).
  Sinks are reached non-driver pins off CTS-inserted cells.
- **Plan** — post-order per-buffer subtree stats (sink count,
  slow-sink count above `median + 5 ps`, min/max arrival). A buffer is
  a resize candidate when its subtree holds slow sinks and no sink
  within `5 ps` of the global min — speeding the fast tail only
  deepens it. Candidates rank `arc_delay × slow_sinks`; the top 3
  retarget **one strength step** toward `root_buf` (`clkbuf_8 →
  clkbuf_16`; strength order is `root_buf` then `buf_list`, so
  `pos − 1` is strictly stronger).
- **Apply** — `retarget_cell_macro` rewrites `cell_macros` /
  `cell_lib_ids` and every pin's macro/lib ids, offsets and driver
  flag in place: nets, names and positions untouched, and it bails
  unless the pin *name* sets match (all `clkbuf_*` share one LEF
  template). One `legalize_inserted_only` per pass, then re-measure.
  Interior `clkbuf_16` may now appear at construction (§2.5); the
  strength order is unchanged and pos-0 buffers are never
  down-targets — the pass only up-targets anyway.
- **Adopt** — a pass's db replaces the working db only while the
  sink-arrival spread strictly improves; ≤ 6 passes, early exit at
  25 ps spread, skipped entirely below 10 ps (gcd's ~2 ps exits
  here). `tree_buffers` is counted *after* this pass because
  retargets rewrite `cell_macros`.

Measured on picorv32: 3 retargets took the spread 70.563 → 38.343 ps
(vs reference 36.209 ps — back inside `max(25 ps, 25%)`). Dummy-load
insert and sink reparent were implemented and measured, then removed:
dummies cost ~250 cells for a *worse* 62.4 ps spread (the
`D−S_r = +4.0 ps` decomposition term is the reference's advantage,
not ours), and the wire term (~1.6 ps) never justified reparenting —
see `docs/results.md` `cts-pin-balance` for the tuning record.

### 2.9 Post-build level repair (`repair_clock_levels`)

§2.8 equalizes *spread*; the `e5-cts-level-repair` diagnosis
(`docs/results.md`, 2026-12-02) showed the remaining criterion-3 gap
is a per-pin *level* shift — mean Δarrival −37.2 ps, shape residual
~8 ps — with req fields ~fully explained by capture/launch clock
arrival deltas. The repair re-implements TritonCTS
`writeDummyLoadsToDb` semantics on top of the settled tree:

- **Sibling groups** — buffer-shaped inserted cells whose input pins
  share one parent net (the root buffer's port-net input is alone →
  never deficient). Groups are scoped **per root**: `plan_dummies`
  sees only buffers whose input-pin net belongs to the repaired
  root's `ClockPinDelays.nets`, so a multi-clock design cannot let
  one root's dummy plan read another root's tree. `legalize_inserted_only`
  stays global — a root's dummies can shift sibling roots' buffer
  placements (bounded; each root's pass re-measures, §5).
- **`outputCap`** — Σ input-pin caps (`sink_cap_rise`, RISE) over the
  non-driver members of the buffer's *output* net; pin caps only, wire
  caps excluded (upstream `// TODO` parity). Dummy inputs already on
  the net count → self-limiting across passes.
- **Plan** — each member below the group max gets greedy picks from
  `CtsConfig::dummy_cells` (default the seven sky130 masters
  `clkbuf_1/2/4/8/16`, `clkinv_2`, `inv_6` — 1-in/1-out non-power
  macros, validated like `buf_list` at repair time), minimizing
  `|cap − deficit|` within a 1 fF overshoot; ≤3 per net, ≤64 per
  pass, ranked deficit-desc/`CellId`.
- **Apply** — `clkdmy_<n>_<root>` seeded at the deficient buffer's
  position, input joined to its output net, output dangling →
  `is_dummy_cell` shape, zero new nets.
- **Adopt** — ≤6 passes; a trial replaces the working db only while
  `spread ≤ baseline + 5 ps` and the scalar key
  `repair_key(spread, min_arrival, baseline_spread)` =
  `(inadmissible, −min_arrival, spread)` strictly improves — level
  floor first, criterion 1 protected by construction. Skipped below
  15 ps spread (gcd's ~2 ps exits here).

Measured on picorv32: 6 dummies (3×`clkbuf_1`, 3×`clkbuf_16`) —
sibling groups were already near-balanced after §2.8 retargets, so
the self-limiting equalization stops early (ref: 56). Level gap mean
−37.2 → −28.2 ps; spread 38.343 → 42.251 ps (inside criterion and
the guard); criterion-3 field maxima improve (`max_slack` 72.5 →
59.9 ps, `min_arr` 72.1 → 59.4, `min_req` 69.7 → 56.5, `min_slack`
71.9 → 59.4 ps) except `max_req` +1.2 ps on the named `_1145x`
engine axis (`arr_abs_ns` re-pinned 0.095 → 0.096). The remaining
~28 ps mean level gap is named: equalization buys *relative* cap
balance, not the uniform level the reference's dummy/`clkbuf_16`-
heavy construction has.

### 2.10 CLI configuration (`CtsArgs`)

`grus-eda cts` exposes the five `CtsConfig` constructor knobs as
optional flags. `CtsArgs::cts_config()` starts from
`CtsConfig::default()` and overrides only the flags present, so a
no-flag run is field-for-field the default configuration.

| Flag | `CtsConfig` field | Default |
|---|---|---|
| `--buf-list <NAMES>` | `buf_list` | `sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2` |
| `--root-buf <NAME>` | `root_buf` | `sky130_fd_sc_hd__clkbuf_16` |
| `--wire-layer <LAYER>` | `wire_layer` | `met2` |
| `--max-loads <N>` | `max_loads` | `8` |
| `--dummy-cells <NAMES>` | `dummy_cells` | `sky130_fd_sc_hd__clkbuf_1 sky130_fd_sc_hd__clkbuf_2 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_16 sky130_fd_sc_hd__clkinv_2 sky130_fd_sc_hd__inv_6` |

`--buf-list` takes one whitespace- or comma-separated value in
strongest → weakest order — the order `pick_buffer` (§2.5) and
`balance_clock_trees` (§2.8) assume. `--root-buf`'s macro is also the
interior upgrade member: when a group's wire severity clears its
level's threshold it joins the candidate ladder at the strong end —
no new flag, the same `root_buf` field serves both roles (§2.5). An
empty list after splitting is a
clap usage error before any input is loaded. Unknown macro or layer
names are not validated at the CLI; they remain the loud `run_cts`
errors (`cts: buffer macro ... not in the tech DB`,
`cts: sizing wire layer ...`), and `--max-loads` below 2 keeps the
existing `run_cts` `>= 2` bail. A `--report` JSON echoes the
configured `cts_buf_list`/`cts_root_buf` (§3).

`--dummy-cells` takes one whitespace- or comma-separated value — the
§2.9 dummy-load candidates. Order is a tie-break only: the greedy pick
searches all candidates by |cap − deficit| and uses list order only on
exact cap ties. Each name must resolve to a 1-input/1-output
non-power macro in the tech DB; unknown or wrong-shaped names are not
validated at the CLI and remain the loud `cts repair: dummy macro ...`
errors inside `dummy_candidates`, resolved at repair time after the
tree build. An empty list after splitting is a clap usage error like
`--buf-list`'s.

---

## 3. Report schema (`CtsReport`, `--report <json>`)

Field names mirror `<d>.cts.reference.json` wherever a direct analogue
exists:

| Ours | Reference field | Notes |
|---|---|---|
| `design`, `clock` | same | `clock` comma-joins when several roots build |
| `cts_root_buf`, `cts_buf_list` | same | echo of config |
| `inserted_instances` | same | cells added — tree buffers only; the reference's count includes its dummy loads |
| `tree_buffers` | same | census by macro name, read back after §2.8 balancing (retargets rewrite `cell_macros`); interior `clkbuf_16` is reachable at construction since §2.5's wire-severity gate — no schema change |
| `dummy_loads` | same | populated by §2.9 `repair_clock_levels` (`clkdmy_*` cells); `{}` when the pass finds nothing to repair. Census by `is_dummy_cell` shape — 1 non-power input + 1 non-power output, output unconnected or `outfan ≤ 1` (the reference's rule); dummy macro names overlap `clkbuf_*` tree buffers, so the census is at cell level, not name level |
| `clock_subnets` | same | `clknet_*` nets created = `tree_buffers` total (same relation as the reference: subnets count only net-driving buffers) |
| `sinks` | same | non-driver pins on the clock root nets |
| `tree_depth` | same | buffers on the longest root→sink path (the `CTS-0102` convention) |
| `avg_sink_wirelength_um` | same | **different quantity**: ours = mean sink→leaf-buffer-output Manhattan distance; the reference is TritonCTS's internal `CTS-0101` "Average sink wire length" (120.66/756.54 µm vs our 18.3/16.7 µm). Recorded definition — the e2e ticket aligns the metric before comparing |
| `clock_net_wirelength_um` + `*_basis` | same | Σ per-net HPWL over the tree's nets (root + `clknet_*`), `pin_pos_dbu` bboxes — the same set the reference census HPWL'd |
| `def_components`, `def_signal_nets` | same | `num_cells()`/`num_nets()` post-mutation |
| — | `cts_wire_unit`, `skew_*_ns`, `latency_*_ns` | deliberately absent: outputs of the *reference* DEF, arriving with `e5-cts-e2e` |

---

## 4. Tests

`cts::tests` (`mod.rs`) + `main.rs` CLI test:

| Test | Covers |
|---|---|
| `test_clock_roots_gcd` | T1: one `core_clk` root on `clk`, `PIN clk` driver, 35 `_*_ CLK` sinks |
| `test_cts_tree_structure_gcd` | T2: clk segment `{PIN clk, root buf A}`; every `clknet_*` driver-first by an inserted `X` pin; all 35 sinks on leaf nets; exact depth balance |
| `test_cts_def_roundtrip_{gcd,picorv32}` | T3: emitted DEF re-parses, `verify_legality` passes in-memory and on re-read, every pre-existing cell keeps status + position |
| `test_cts_untouched_def_identical` | T4: PINS block, all component lines, all non-`clk` net lines byte-identical; control net `ctrl.state.out[1]` member positions + HPWL unchanged |
| `test_cts_propagated_sta_{gcd,picorv32}` | T5: propagated STA on the re-parsed CTS DEF; every original sink keeps a propagated arrival; gcd spread soft-bounded (≤ 0.5 ns — the "tens-of-ps band" is informational) |
| `test_cts_census_picorv32` | T6: 1,597 sinks, depth 3–6, census 100–450 (the ~200-buffer league); §2.9 census: `dummy_loads` non-empty, `clkdmy_` cell count == `dummy_loads` total, `tree_buffers + dummy_loads == inserted_instances`, every `clkdmy_` cell `is_dummy_cell`-classified |
| `test_cts_repair_key` | §2.9 adopt key: level-first ordering, `SPREAD_GUARD_NS` boundary (== admissible, +1e-4 ns inadmissible), guard dominates level, spread tie-break |
| `test_cts_plan_dummies_gcd` | §2.9 planner on the raw post-§2.8 tree: guaranteed non-empty plan (manufactured deficit when needed), insert well-formedness (`buffer ∈ inserted`, output-net membership, candidate macro), per-net/per-pass caps + overshoot, determinism |
| `test_cts_plan_dummies_scope` | per-root `scope_nets` filter: empty scope → empty plan; single-group scope → only that group's inserts; full scope == root scope on single-clock designs (scoping is a no-op today, load-bearing only multi-clock) |
| `test_cts_plan_dummies_picorv32` | self-limiting convergence: post-repair db plans nothing (pass-1 dummy caps count toward `outputCap`) |
| `test_cts_apply_dummy` | insert shape: `is_dummy_cell`-classified, output pin unconnected, input joined to `ins.net`, seeded at the buffer's position, `buffer_output_cap` delta ≈ picked `cap_pf` |
| `test_cts_root_errors` | T7: same-port dedup; missing port errors without mutating; virtual-only `Sdc` (hand-built — `parse_sdc` rejects design-clock-free files) errors |
| `test_cts_config_default_dummy_cells` | `CtsConfig::default().dummy_cells` equals the previous seven `DUMMY_CANDIDATES` entries in order |
| `test_group_wire_tau_ns_{exact,degenerate,monotone}` | §2.5 severity: closed-form two-member mean-branch Elmore, empty→0, monotone in member spread |
| `test_pick_buffer_{short_wire_cap_pick,long_wire_upgrades,long_wire_cap_overflow,short_wire_cap_overflow,root_buf_dedup}` | §2.5 sizing: gate closed → cap rule picks `clkbuf_8`; severity above threshold admits `root_buf` at the strong end; overflow falls back to strongest *admitted* entry on both sides of the gate; `root_buf` repeated in `buf_list` dedups by name |
| `cli_cts_parse_and_gcd_e2e` | parse: missing any of `--tlef/--lef/--lib/--def/--sdc/--def-out` errors; e2e: gcd run emits DEF + report JSON, re-parse + legality pass |
| `cli_cts_config_flags` | parse/config: no flags → `cts_config()` equals `CtsConfig::default()` field-for-field; `--buf-list`/`--dummy-cells` comma/whitespace split + order; all five overrides; empty `--buf-list`/`--dummy-cells` parse-errors; `cts --help` documents defaults + ordering/tie-break |
| `cli_cts_nondefault_buf_list_reaches_run_cts` | e2e: non-default `--buf-list` fails inside `run_cts` naming the missing macro; no DEF/report written |
| `cli_cts_nondefault_dummy_cells_reaches_run_cts` | e2e: non-default `--dummy-cells` fails inside `dummy_candidates` naming the missing macro; no DEF/report written |

**Fail-proof** (recorded in `docs/results.md`): collapsing `partition` to a
single group turns `test_cts_tree_structure_gcd` and
`test_cts_census_picorv32` red (`depth 1`); restored green. A one-group-per-
sink mutation was also tried first — it loops the level construction
forever (group count never shrinks), which is itself the constructor's
load-bearing property. §2.9 breaks: inverted `repair_key` level term →
`test_cts_repair_key` red; dropped `scope_nets` filter →
`test_cts_plan_dummies_scope` red; `plan_dummies` → empty →
`{gcd,scope,apply_dummy,census}` red; `apply_dummy` connecting the output
→ `is_dummy_cell`/census red; `buffer_output_cap` ignoring `clkdmy_` pins
→ `test_cts_plan_dummies_picorv32` red (self-limiting broken).
`cts-drive-strength` breaks: `group_wire_tau_ns` → 0 →
`{exact,monotone,long_wire_upgrades,long_wire_cap_overflow}` red;
leaf level pinned to the trunk threshold → `test_picorv32_cts_e2e` red
(`_11453_`/`_11459_` `max_req_ns` ~105–108 ps > 96 ps floor). Restored
green both times.

---

## 5. Known gaps / limitations

- `dummy_loads` is populated by §2.9 but thin (ours 6 vs ref 56 on
  picorv32): sibling groups are near-balanced under uniform `clkbuf_16`
  construction (§2.5 — §2.8's retarget pass now finds no weaker buffers
  to strengthen on these trees), so the self-limiting equalization stops
  early — the reference's `inserted_instances` is still larger than its
  `clock_subnets` by more than ours is.
- A per-pin *level* shift remains after §2.9: mean Δarrival ~−17 ps
  (ours 0.750–0.785 vs ref 0.757–0.794 ns on picorv32; was −28.2 ps
  pre-drive-strength). Sibling equalization buys *relative* cap balance
  only — the uniform level the reference's dummy/`clkbuf_16`-heavy
  construction has needs a different operator (uniform level padding
  cannot move slack fields: same-clock launch/capture shift together).
  Spread is bounded; absolute pin latencies are not fully, and they feed
  `PICORV32_CTS`'s abs floors. The level shift's drive-strength side is
  now priced (`cts-latency-preserve`): uniform `clkbuf_16` leaf drive
  costs ~25 ps of picorv32 `lat_min` via 7.9 fF leaf inputs loading
  trunk outputs, and no level-uniform geometry gate separates jpeg's
  leaf groups from picorv32's — strength-selective refinement is
  measured closed; uniform level padding or topology work remains the
  only open operator (results entry 2026-12-21).
- `avg_sink_wirelength_um` is a recorded proxy, not TritonCTS's `CTS-0101`
  quantity (see schema table).
- Inserted buffers seed `Unplaced` and legalize into free gaps;
  TritonCTS's tree placement optimizes for trunk topology we do not model —
  our clock-net HPWL is consequently higher (450 vs 370 µm gcd; 16,321 vs
  12,749 µm picorv32 — the uniform `clkbuf_16` tree legalizes into
  different gaps, +5.1%/+0.4% HPWL vs the pre-drive-strength tree) and
  insertion delay comparable but not identical (0.324 vs 0.315 ns gcd).
- A clock-as-data tap or pre-existing buffer input on the root net would be
  treated as a sink — legal but not skew-modelled (named, unexercised on
  the committed designs).
- Cell-driven root nets (internal/generated clocks) are accepted by
  `clock_roots` but untested — no fixture (tests.md T7 names this
  reviewed-only). Multi-root runs across distinct nets are likewise
  unexercised; the committed SDCs carry one design clock each.
- §2.9 per-root scoping is unit-test-verified only — no committed
  fixture has >1 design clock. `plan_dummies` sees only the repaired
  root's `delays.nets`, but `legalize_inserted_only` is global, so a
  root's dummy inserts can shift a sibling root's buffer placements;
  bounded (each root's pass re-measures and the adopt guard protects
  its own spread), unmeasured on a real multi-clock design.
- picorv32's negative setup WNS (−1.77 ns) matches the reference's own
  (−1.78 ns on its `cts_placement_rc` golden) — a design property, not a
  CTS regression.

---

## 6. Strict e2e comparison (ticket 4 `e5-cts-e2e`, `v0.5.1`)

Ours-side DEFs come from `tests/designs/generate_cts_ours.sh <d>` — host-side
`grus-eda cts` on `<d>.placed.def` + `<d>.cts.sdc`, emitting
`<d>.cts.ours.def` + `<d>.cts.ours.report.json` (gcd's pair committed,
picorv32's gitignored > 1 MB, both byte-deterministic). The gate
(`cts_e2e`, tests `test_{gcd,picorv32}_cts_e2e`) re-parses the emitted DEF,
runs `estimate_placement_parasitics` (met2) + propagated STA — the golden's
`cts_placement_rc` regime — and compares per endpoint field; the reference
`worst_clock_skew` scalars are not the skew bound (see the reference-setup
axis). `cts_decomposition` (`test_{gcd,picorv32}_cts_decomposition`,
`--nocapture`) prints the three axes every outside-bound value is named
from: **engine** (our STA on the reference DEF vs golden), **tree-shape**
(our STA on our DEF vs our STA on the reference DEF), **total** (our STA on
our DEF vs golden — the gated comparison).

| Criterion | Bound | gcd | picorv32 |
|---|---|---|---|
| 1 skew (clock-pin spread) | `max(25 ps, 25%)` | **met** — 1.811 vs 1.372 ps | **met** (§2.5 + §2.8 + §2.9) — 35.014 vs 36.209 ps (was 70.563 pre-balance, 38.343 post-balance, 42.251 pre-drive-strength — ours now inside the reference's own spread) |
| 2 max insertion delay | within 15% | **met** — 0.323751 vs 0.314567 ns (+2.9%) | **met** — 0.785423 vs 0.793474 ns (−1.0%) |
| 3 per-endpoint STA | `max(5 ps, 1%)` | **named residual, tree-shape** — all fields inside `GCD_CTS` floors; worst `_412_/D.max_arr_ns` 10.3 ps, per-pin shift ~+10 ps late (was ~9.5 ps early pre-drive-strength) | **named residual, tree-shape level-shift + engine** — floors re-measured post-drive-strength (§2.5): worst `_11313_/D.max_slack_ns` 73.1 ps, `min_slew` 18.4 ps, `tns_max` 2.894 ns, `_11459_/D.max_req_ns` 80.5 ps |
| 4 census + HPWL | informational | printed | printed |

Why the residual is tree-side, not engine-side: on the same TritonCTS DEF
our engine reproduces every clock-pin latency to ≤0.41 ps (picorv32) /
≤0.23 ps (gcd), so a spread or latency gap in `total` can only come from
the tree we built. `cts-pin-balance` closed the *spread* half with the
§2.8 retarget pass; `e5-cts-level-repair` (§2.9) then bought ~9 ps of
the per-pin *level* shift with TritonCTS-class dummy loads — mean Δ
−37.2 → −28.2 ps; `cts-drive-strength` (§2.5) cut it again to ~−17 ps
(ours 0.750–0.785 ns vs ref 0.757–0.794 ns) by giving every leaf group
uniform `clkbuf_16` drive — but the remaining ~17 ps is named: sibling
equalization is self-limiting and cannot buy uniform level. The engine
axis on picorv32's `_1145x`/`_0998x` `resetn`-launched cluster (the E3.5
cell-stage regime, ≤ ~54 ps on `max_req`, ~17 ps on slew) stays out of
scope. The floors in `CtsTol`/`PICORV32_CTS_SKEW_ABS_NS` hold the
measured values, each documented in `docs/results.md` (`e5-cts-e2e`,
`cts-pin-balance`, `e5-cts-level-repair`, `cts-drive-strength`). Five
floor re-pins moved **up** on measured residuals — `slack_abs_ns`
0.072 → 0.073 under `cts-pin-balance`, `arr_abs_ns` 0.095 → 0.096 under
`e5-cts-level-repair` (the `_1145x`-cluster `max_req` drifted +1.2 ps),
and `slack_abs_ns`/`slew_abs_ns`/`tns_abs_ns` 0.073 → 0.074 /
0.017 → 0.019 / 2.6 → 2.9 under `cts-drive-strength` (uniform strong
drive shifted per-pin latencies *and* edge rates — same tree-shape
residual class); every other re-pin went down or held (lineage in the
`cts/mod.rs` comments). `cts-latency-preserve` measured the
insertion-latency side of the §2.5 tradeoff and shipped no code
change, so this e2e surface — ours DEFs, floors, and the table above —
is untouched.

The reference-setup axis also records a convention gap worth knowing
before comparing skews: the golden's `skew_setup`/`skew_hold` scalars
(`worst_clock_skew -setup/-hold`, signed) differ from the latency-fields
spread the criterion bounds — gcd −1.373 ps ≈ spread 1.372 ps (same
quantity, sign aside); picorv32 −34.165 ps vs spread 36.209 ps (2.0 ps of
definition gap, setup checks a register→register pair while the latency
fields span all 1,597 pins).
