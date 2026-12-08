# n7-activity-golden: first per-pin OpenSTA activity golden on picorv32 giant-SCC pins

`n7-model-semantics` (merged, measurement-only) narrowed the
picorv32 comb-feed overshoot (+44.7 % Combinational group feed)
to the **local-marginal independence assumption** of the
`{prob_one, eff_toggles}` map and pre-registered the next
discriminator: a per-pin OpenSTA *activity* golden on a
deterministic giant-SCC sample, via the committed
`tests/designs/picorv32/pico_act_probe.tcl` pattern
(`get_property <pin> activity` inside the librelane container).

Today the only per-pin activity goldens are microbench fixtures
(`mbs.activity.reference.json` etc.); picorv32 has none — the
5,922 `cyclic_unconverged` candidates and the 6,061-node
seq-feedback SCC have never been compared against OpenSTA at
pin granularity.

## Goal

Produce the first real-design per-pin activity golden and the
first ours-vs-OpenSTA per-pin activity comparison:

1. **Deterministic pin sample.** Select ~32–64 pins/nets from
   the giant SCC (the 6,061-member component holding 95.9 % of
   still-moving candidates — regenerate the census with the
   same ephemeral `GRUS_CYCLIC_*` instrumentation approach as
   runs #131/#132, or reuse the salvaged `/tmp/n7-*` artifacts
   if still present under `.kurena/artifacts/`). Stratify the
   sample: still-moving vs converged candidates, comb vs seq
   producers, spread across topo levels, and include the
   reconvergent-in-set subset the A-comb probe flagged (19.6 %
   of still-moving comb). The selection rule must be written
   down so the sample is reproducible.
2. **Extended probe.** Generalize `pico_act_probe.tcl` (or add a
   sibling script) to read a pin list and emit
   `pin<TAB>activity` rows; run it in the librelane container on
   `picorv32.placed.def` + `picorv32.sdc` exactly as the
   existing probe does.
3. **Golden file.** Commit the OpenSTA per-pin activity output
   (density, P(1), source per pin) — small (<1 MB), following
   the `*.activity.reference.json` convention or a documented
   TSV/JSON equivalent.
4. **Ours-side dump + comparison.** Dump our `{prob_one,
   eff_toggles}` (or the resolved per-net activity map) at the
   same pins via ephemeral instrumentation (reverted before
   commit, `/tmp` artifacts), and record a comparison table in
   `docs/results.md`: per-pin ours vs OpenSTA density/P(1),
   aggregate divergence inside vs outside the SCC, and whether
   the divergence pattern matches the reconvergent
   double-counting hypothesis (e.g. ours ≫ OpenSTA concentrated
   on reconvergent cones, ~parity elsewhere).

## Phase B — none in this ticket

This is a fixture + measurement ticket. A model fix is a
*later* ticket gated on what the comparison shows. If the
comparison already makes the carrier unambiguous (e.g. a clean
factor-of-2 on reconvergent pins only), record that as the
named next step — do not fix here.

## Measurement / constraints

- OpenSTA is GPL — probe runs the tool, we commit only its
  *output* (same boundary as every existing golden).
- Determinism: probe output must be stable across two
  container runs (`cmp`-clean); record both.
- `cargo test --workspace --profile verify` + clippy green
  (docs/fixture-only change expected — no `crates/` edits
  unless the ours-side dump needs a committed diagnostic knob,
  which must be justified in the design doc).
- Version bump iff shipped output changes (expected: none).

## Files

- `tests/designs/picorv32/pico_act_probe*.tcl` — extended or
  sibling probe script
- `tests/designs/picorv32/*activity*.reference.*` — committed
  golden (exact name per repo convention)
- `tests/designs/picorv32/generate_*` or README — regeneration
  command documentation if a script is added
- `docs/results.md` — comparison table + verdict-of-record
- `docs/status.md` — N7 residual updated with the golden's
  existence and headline finding
- `kurena/tasks/n7-activity-golden/design/` — selection rule,
  sample manifest, pre-registered reading of the comparison
