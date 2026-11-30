# n7-power-gap — Overview

## Goal

Close the N7 power-estimator total gap that dominates the E8 IR-drop
residual: our `estimate_power` feed sits at **−72.5 % on gcd / −43.5 % on
picorv32** vs OpenSTA's per-instance `report_power -instances` feed
(`inst_feed_total_w`, `docs/status.md` E8 row). The ticket decomposes the
gap first (acceptance requires the table in `docs/results.md` *before* any
fix), then attacks the largest measured contributor, re-measures the E8
gate, and names what remains.

## What the measurement already shows (this planning pass, all real runs)

The gap is **not** in the power math — it is in activity resolution.

**Group splits, no annotation, `window_s = 1.0`** (OpenROAD
`report_power -digits 6` inside `librelane:3.0.16`, same regime as
`generate_irdrop_ref.sh` step A; ours from `grus-eda power` on the same
placed DEFs):

| design | axis | Sequential int/sw/leak/total | Combinational int/sw/leak/total | total |
|---|---|---|---|---|
| gcd | OpenSTA | 3.315968e-4 / 4.473182e-5 / 2.98e-10 / 3.763289e-4 (36.3 %) | 2.696101e-4 / 3.902124e-4 / 8.0e-10 / 6.598233e-4 (63.7 %) | **1.036152e-3** |
| gcd | ours | 2.847683e-4 / 0 / 3.0e-10 / 2.847686e-4 | 1.13e-7 / 7.5e-8 / 9.9e-10 / 1.89e-7 | **2.849576e-4** |
| picorv32 | OpenSTA | 8.555623e-3 / 1.585804e-3 / 1.37e-8 / 1.014144e-2 (70.4 %) | 3.122240e-3 / 1.132057e-3 / 2.45e-8 / 4.254322e-3 (29.6 %) | **1.439564e-2** |
| picorv32 | ours | 8.120983e-3 / 0 / 1.37e-8 / 8.120997e-3 | 2.0e-6 / 4.56e-6 / 2.6e-8 / 6.58e-6 | **8.127580e-3** |

Ours resolves `clock=1 input=35 propagated=1 unknown=232` on gcd and
`clock=1 input=101 propagated=1 constant=106 unknown=6602` on picorv32 —
**every sequential-feedback cone and everything downstream of it lands
`Unknown {0,0}`**, zeroing switching power and combinational internal
power. Sequential *internal* is already close (gcd −14 %, picorv32 −5 % —
the clock-block part that does not need cone activity). The entire gap is
the "unknown-net semantics" named residual, refined: our single Kahn pass
in `activity.rs::propagate` cannot resolve cyclic cones; OpenSTA iterates
them.

**OpenSTA resolves the cones.** Per-pin `get_property <pin> activity` on
gcd returns `propagated` on every sampled pin — combinational *and*
sequential (flop `D`/`Q` pins carry e.g. `4.7123e7/0.423 propagated`).

**The converged semantics are now measured**, on a purpose-built probe
(`tmp/n7probe/mbs2.def`, 20 ns and 40 ns SDC, `report_activity_annotation`
+ per-pin activity + `report_power`):

| cone | OpenSTA result | rule it pins |
|---|---|---|
| `f0`: `D = a XOR Q` grounded loop | `Q = 5.0e7/0.5 propagated` | cyclic cone **resolves**; `Q` density clipped at `f_clk` |
| `f1`: `D = a AND Q` → contraction | `Q = 0/0 propagated` | converged-to-zero is `propagated`, **not** `unknown` |
| `f2`: `D = !Q` toggle, no input | `Q = 0/0 unknown` | non-convergent/autonomous cone stays `unknown` |
| `f3`: `D = a AND Q0` (P→0.25) | `Q = 2.75e7/0.25 propagated` | `P_Q = P_D`; unclipped `d_Q = d_D` verbatim |
| `f4`/`f5`: mutual `D = a XOR Q_other` | both `Q = 5.0e7/0.5 propagated` | multi-flop loop converges, clip applies |
| `fw`/`fc`/`fb`: `Q→D` direct/buf loops, no input | `unknown` | autonomous sequential cone → `unknown` |
| comb values (`u_xg/X`, `u_xh/X`) | `5.5e7/0.5`, `2.75e7/0.25` | our `bool_expr` prob/sensitivity model is **bit-exact** vs OpenSTA |

Two derived rules, both verified at two clock periods (20 ns → clip
5.0e7, 40 ns → clip 2.5e7, input seed `f_clk/10`):

1. **Sequential output rule**: `P_Q = P_D` (inverted output `1−P_D`),
   `d_Q = min(d_D, f_clk)` where `f_clk = 1/period` — a registered output
   cannot toggle faster than the clock. This replaces the AP3 verbatim
   `{P, d}` copy; it is invisible on `mba` (its `d_D = 5e6 < f_clk`) and
   only bites inside feedback loops where densities inflate past `f_clk`.
2. **Cyclic propagation**: leftover `Default` candidates iterate `{P,d}`
   to a fixed point; cones with no path to a resolved seed stay `unknown`
   (toggle, counter, `Q→D` loops), converged cones — including to `{0,0}` —
   become `propagated`.

**Our current output on the same fixture** (`grus-eda power`, mbs3.def —
the comb ring removed because our DEF levelizer rejects true combinational
loops): total `1.83e-5 W`, switching `0`, `unknown=16` vs OpenSTA
`3.99e-5 W`, switching `1.62e-5 W` — a −58 % total / −100 % switching gap
on 16 cells, the same signature as gcd/picorv32 at scale.

## Prior evidence this ticket builds on

- `docs/results.md` N7/AP1–AP4 entries and `mba.activity.reference.json`:
  the combinational propagation model and seed defaults are already
  bit-exact vs OpenSTA on feedforward cones — the residual is purely the
  cyclic region `propagate` cannot enter.
- `kurena/tasks/activity-propagation/design/` — the probe/golden fixture
  pattern this ticket reuses (`generate_activity_ref.sh`,
  `*.activity.reference.json`, per-pin `get_property <pin> activity`).
- `tests/designs/generate_irdrop_ref.sh` — step A already runs
  `report_power -digits 6` (group table sits in `irdrop_a.log`) and step B
  already parses all four component floats of `inst_power.rpt`; it just
  discards three. The decomposition needs **no new OpenROAD run**.
- `crates/grus-eda-core/tests/irdrop.rs::test_irdrop_reference_power_axis`
  — the existing estimator/mesh/total decomposition instrument; the new
  test extends the same load path.

## This ticket

1. **Decomposition first** (decomposition.md): extend
   `generate_irdrop_ref.sh` step B to emit a per-instance component TSV and
   parse the group table into `power_groups`; regenerate both designs'
   reference JSONs; add a diagnostic test that prints the ours-vs-OpenSTA
   group/component table; record the BEFORE table in `docs/results.md`.
2. **Fixture** (fixture.md): commit `tests/designs/microbench/mbs.*` — the
   probe design minus the comb ring (which our levelizer rejects anyway),
   plus `generate_seqcone_ref.sh` emitting `mbs.activity.reference.json`
   and a filtered transcript. This pins every measured rule above.
3. **Implement** (propagation.md): extend `activity.rs::propagate` — Kahn
   pass unchanged for the acyclic majority; leftover cyclic candidates get
   a groundedness analysis, `{0,0}` init, worklist fixed-point iteration
   with the `min(d_D, f_clk)` sequential clip, per-candidate eval budget,
   and `unknown` marking for ungrounded/non-converged cones.
4. **Re-measure** (tests.md, docs.md): `mbs` golden green; `mb`/`mbw`/`mba`
   goldens bit-identical; regenerate the four `*.irdrop.voltage.ours.*.csv`
   + `*.irdrop.summary.ours.json` via `grus-eda irdrop`; re-run the E8
   gate; write before/after `inst_feed_total_w` deltas and name the
   remaining residuals in `docs/status.md`/`docs/results.md`/`docs/roadmap.md`.

## Decision structure

- **Branch F (fix lands, expected)**: the measured model is small enough
  for one ticket — one function extension in `activity.rs`, one new
  fixture, regenerated goldens. Acceptance's "at least one named residual
  closed or materially reduced" is met by the unknown-net-semantics
  residual if `inst_feed_total_w` deltas shrink materially (prediction:
  single-digit % remaining, to be measured — no tolerance claims).
- **Branch P (partial)**: if iteration reveals the residual is wider than
  the model (e.g., converged values diverge from OpenSTA's), land the
  decomposition + fixture + whatever subset verifies, and sequence the
  rest in `docs/roadmap.md` — same disposition rule as AP1–AP4.

## Honest scope notes

- **OpenSTA is GPL** (AGENTS.md §3): its source must not be read. Every
  rule above comes from `get_property <pin> activity` /
  `report_activity_annotation` / `report_power` output inside the pinned
  `librelane:3.0.16` image — the probe transcripts are the spec.
- The clip `min(d_D, f_clk)` is measured at `P ∈ {0, 0.25, 0.5}` unclipped
  and `P = 0.5` clipped, at two periods. A `P ≠ 0.5` *clipped* case could
  not be constructed cheaply (feedback + asymmetry fights the density
  buildup); the fixture carries the discriminating attempt and the
  residual is named if it stays unmeasured.
- `QN` (`state_var_n`) outputs, `latch` cells, and multi-clock designs are
  unmeasured for the clip — v1 applies the ff rule uniformly where the
  SDC first period is the only clock rate on record; each is a named
  residual, not a silent assumption.
- True combinational loops cannot occur in our `DesignDb` — `parse_def`
  levelization rejects them (`combinational loop: N pins could not be
  levelized`, measured on the probe's inverter ring). OpenSTA resolves
  such rings to input-seed values; our pipeline never sees them, so no
  rule is needed.
-
  `docs/roadmap.md`'s AP3 line already claims "resolution iterates to a
  fixed point" — the code never did (single Kahn pass); this ticket makes
  the claim true and fixes the wording.
- Annotated (VCD/SAIF) runs share `resolve_activity`: seeds inside cyclic
  cones now ground the iteration, so annotated results on real designs
  will shift too. That is the same model OpenSTA applies under
  annotation; the shift is re-measured and recorded, not assumed.

## Files

- `crates/grus-eda-core/src/activity.rs` — `propagate` extension:
  leftover-candidate analysis, groundedness, iteration, seq clip,
  budget → `Unknown`; possible `ActivityResolution` diagnostic fields.
- `crates/grus-eda-core/src/power.rs` — tests only (mbs golden test;
  diagnostics mirror if a field is added).
- `crates/grus-eda-core/tests/irdrop.rs` — decomposition diagnostic test.
- `tests/designs/microbench/` — new `mbs.def`, `mbs.sdc`, `mbs_p40.sdc`,
  `generate_seqcone_ref.sh`, `mbs.activity.reference.json`, filtered
  transcript.
- `tests/designs/README.md` — `mbs` fixture line.
- `tests/designs/generate_irdrop_ref.sh` — step B: components TSV +
  `power_groups`; step D: publish both.
- `tests/designs/{gcd,picorv32}/` — regenerated `*.irdrop.reference.json`,
  new `*.irdrop.inst_power.components.tsv`, regenerated
  `*.irdrop.voltage.ours.*.csv` + `*.irdrop.summary.ours.json`.
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md` — decomposition
  table, before/after deltas, residual names, AP3 wording fix.
- `kurena/tasks/n7-power-gap/` — spec + these design docs.
- `Cargo.toml`, `Cargo.lock` — workspace patch bump in the functional
  commit.
