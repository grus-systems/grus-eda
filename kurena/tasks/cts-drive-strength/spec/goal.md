# cts-drive-strength: wirelength-aware interior buffer drive-strength selection

Change clock-tree buffer sizing from capacitance-only coverage to
wirelength/resistance-aware drive-strength selection, so that long
clock segments are driven strongly enough that wire RC does not pass
directly into arrival-time variance. Production change with
before/after measurement on the committed probe harnesses.

Public baseline facts (all committed in this repository):

- `tests/designs/jpeg/cts_variance_probe_census.json` convicts the
  buffering mechanism: arrival-deviation slope per unit wire length is
  0.298 ps/um for grus-eda versus 0.062 ps/um for TritonCTS at jpeg
  (4.8x ratio), while wire-length variation itself differs only 1.27x.
  Variance enters at tree level 2 (61% share) — long upper-level
  segments driven weakly. At picorv32 scale the mechanism is inert
  (slopes ~0) and grus-eda wins the skew comparison; any change must
  not regress picorv32.
- `crates/grus-eda-core/src/cts/tree.rs` `pick_buffer` currently: (1)
  constrains interior buffers to `buf_list` = clkbuf_8/4/2 — clkbuf_16
  is root-only, so interior segments can never be driven stronger than
  clkbuf_8 no matter the wire length; (2) sizes by capacitance coverage
  only (output-pin `max_cap` >= pin caps + wire cap estimate) and picks
  the WEAKEST covering candidate — wire resistance never enters the
  decision, yet wire R is what produces the RC slope.
- `tests/designs/jpeg/cts_probe_census.json` baseline numbers to beat
  at jpeg: arrival stdev 16.7 ps, wcs_setup +0.068 ns, slope 0.298
  ps/um — while preserving the wins: inserted instances 628 vs
  reference 1,040, min latency 0.989 ns vs 1.214 ns.

## Direction (guidance, not prescription)

The implementer chooses the exact selection rule; the design constraint
is that drive strength must respond to segment wire length/resistance,
not only capacitance. Natural options include admitting clkbuf_16 (or
the strongest configured family member) into interior candidacy for
long segments, or sizing so driver output resistance dominates segment
wire resistance. Document the chosen rule and its rationale in
docs/e5-cts.md. Do not copy TritonCTS code (BSD reading is permitted,
implementations are our own).

## Pre-registered success criteria

Measured via the existing committed probe harnesses (jpeg + picorv32,
same-input comparison, no new probe infrastructure needed — the probes
re-run fresh legs):

1. jpeg arrival stdev improves materially toward the reference 9.1 ps
   (no fixed pass threshold — the before/after delta is the evidence).
2. jpeg slope (ps/um) drops materially from 0.298.
3. picorv32 skew/stdev do not regress beyond noise (the design where
   we already win must keep winning).
4. Cost guardrails: inserted-instance count stays clearly below the
   TritonCTS 1,040 at jpeg; min latency does not regress toward the
   reference's +0.22 ns.
5. All existing CTS regression tests pass after golden regeneration,
   including the e2e skew criteria.

## Non-goals

- No tree-depth or topology construction changes in this ticket
  (depth-responsive construction is a separate candidate).
- No dummy-load insertion changes.
- No changes to the probe harnesses themselves beyond what fresh-leg
  re-measurement requires; census JSONs are historical records and
  must not be edited. New before/after evidence goes into the
  docs/results monthly shard.

## Files

- `crates/grus-eda-core/src/cts/tree.rs` (sizing logic)
- `crates/grus-eda-core/src/cts/mod.rs` (config surface if needed)
- `docs/e5-cts.md` (rule documentation)
- `docs/results/` monthly shard (before/after measurement)
- golden test data regeneration as needed
