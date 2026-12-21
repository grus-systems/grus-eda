# cts-latency-preserve — Overview

Recover the insertion-latency advantage lost to `cts-drive-strength`
(v0.18.27) without giving up its jpeg arrival-variance win — or measure
and document why the tradeoff is intrinsic. Measurement-first: answer
the spec's pre-registered questions with targeted experiments on the
committed probe harnesses, then ship a production change only if a
configuration dominates the merged baseline.

## The tradeoff being investigated

v0.18.27's level-aware severity gate never discriminates on the
committed designs: the leaf floor (0.01 ps) and trunk gate (0.15 ps)
both sit below every observed construction-time severity, so **all**
non-root interior buffers are `clkbuf_16` on gcd/picorv32/jpeg
(628/230/6 buffers; committed histogram in
`docs/results/2026-12.md`, cts-drive-strength entry). Measured cost
(v0.18.27 after-numbers, same hash-pinned inputs and analysis surface
as the committed census):

| metric | jpeg before → after (ref) | picorv32 before → after (ref) |
|---|---|---|
| arrival stdev | 16.689 → **13.352 ps** (9.138) | 10.009 → **8.755 ps** (6.687) |
| arrival spread | 71.154 → 67.094 ps (56.389) | 42.222 → **35.333 ps** (36.209) |
| pin-level slope | 0.29848 → **0.17276 ps/µm** (0.06223) | −0.01630 → 0.13734 ps/µm (0.00716) |
| wcs_setup | +0.068289 → +0.066239 ns (−0.047685) | −0.042016 → **−0.033094 ns** (−0.034165) |
| lat_min | 0.989181 → 1.010002 ns (1.213513) | 0.724697 → 0.750003 ns (0.757265) |
| lat_max | 1.060335 → 1.077096 ns (1.269902) | 0.766919 → 0.785336 ns (0.793474) |
| inserted instances | 628 → 628 (1,040) | 236 → 236 (253) |

The latency move is *toward* the reference — our faster-tree advantage
shrank (jpeg gap 224 → 204 ps, picorv32 gap 33 → 7 ps). Mechanism
(committed Liberty `sky130_fd_sc_hd__tt_025C_1v80.lib`, pin `A`):
`clkbuf_16` `rise_capacitance` 7.894 fF vs `clkbuf_8` 4.157 fF — every
upgraded buffer presents ~1.9× the input load to its driver, and the
load compounds once per tree level on the root→sink path.

## Why a refinement might exist

- The jpeg variance win is attributed to *leaf* drive strength: leaf
  edges are driver-R·C_load dominated, and the previous ticket's
  threshold iteration measured that *mixed* leaf strengths are the
  harmful mode (0.05 ps split → jpeg stdev 17.76 ps, picorv32 14.83 ps —
  both worse than baseline), not strong drive per se. picorv32's own
  stdev/spread *improved* under uniform strong leaf drive.
- The two designs' leaf severity distributions overlap
  (jpeg L0 tau 0.018–0.307 ps, p50 0.038; picorv32 L0 0.021–0.084) —
  a single tau threshold cannot cleanly separate "jpeg leaf" from
  "picorv32 leaf". The spec leaves open other gate dimensions
  (absolute wire length µm, level-aware scaling) and, failing those,
  an honest documented tradeoff.
- Whether the +21/+25 ps latency cost sits at leaf level (strong leaf
  inputs loading trunk outputs) or trunk level (strong trunk inputs
  loading upper levels) is unmeasured — the factorial ablation answers
  it directly.

## Experiment strategy (detail in `experiments.md`)

**Phase A — construction-time group-feature dump** (host-only,
temporary `eprintln!` instrumentation in `tree.rs`, removed before
commit): one `grus-eda cts` run per design (jpeg, picorv32, gcd on the
same inputs the probes pin) emits per-group level, member count,
`group_wire_tau_ns`, mean/max branch distance µm, bbox half-perimeter
µm, `c_est`, and the pick. Buffer macro choice cannot feed back into
construction — groups are partitioned on pre-legalization seed
positions and the `clkbuf_8`/`clkbuf_16` A-pin offsets (the only
strengths the cap rule admits on the committed designs) differ by
≤ 25 dbu — so **one dump captures the decision features of every
threshold variant**; separability analysis is offline, not a
rebuild-per-threshold loop.

**Phase B — factorial strength configurations** on the committed probe
harnesses (`cts_probe.sh` + `cts_variance_probe.sh`; phases
`artifacts`/`ours`/`ref`/`analyze`/`geometry`/`compare` — never
`census`, which writes the committed census JSONs): leaf strength ∈
{weak, strong} × trunk strength ∈ {weak, strong} gives four legs, plus
threshold-scan or wirelength-gate legs only where Phase A shows a
candidate separation. Const edits in `tree.rs` are the variant
mechanism — the harness `ours` phase runs `cargo build --release` then
`grus-eda cts` with zero flag overrides, the same iteration pattern
`cts-drive-strength` used.

## Decision rule (detail in `decision.md`)

A configuration is adopted iff, against a freshly re-measured
v0.18.27 baseline on identical inputs:

1. jpeg arrival stdev and pin-level slope do not regress (band stated
   in `decision.md`),
2. picorv32 `lat_min` materially recovers toward the pre-change
   0.725 ns (band stated in `decision.md`),
3. no guardrail breaks: dummy-load explosion (the mixed-strength
   failure signature), inserted-count growth, e2e floor loosening,
   or golden regeneration without justification.

Otherwise the ticket closes as a **documented negative result**: the
intrinsic-tradeoff record in `docs/e5-cts.md` plus the full
experiment table (stdev, slope, lat_min, inserted count per
configuration on both designs, including negative legs) in
`docs/results/2026-12.md`.

## Doc map

- `experiments.md` — Phase A dump spec, Phase B variant matrix, probe
  commands, metrics extraction, iteration/record rules.
- `decision.md` — dominance criteria, production-change shapes,
  negative-result criteria.
- `steps.md` — commit sequence for both branches.
- `docs.md` — documentation update checklist.
- `tests.md` — test plan, conditional on which branch lands.

## Expected touched paths

- `crates/grus-eda-core/src/cts/tree.rs` — only if a production change
  emerges (const retune or a wirelength-gate severity dimension).
- `crates/grus-eda-core/src/cts/mod.rs` — unit tests only if the
  production change adds a helper/gate; no `CtsConfig`/CLI surface is
  planned either way.
- `Cargo.toml` — `[workspace.package]` patch bump, production branch
  only (docs-only branch bumps nothing).
- `docs/e5-cts.md` — the refined rule or the intrinsic-tradeoff record.
- `docs/results/2026-12.md` + `docs/results.md` — the experiment table
  and before/after evidence, either way.
- `docs/status.md` — E5 row / follow-up #4.
- `tests/designs/gcd/gcd.cts.ours.{def,report.json}` and
  `tests/designs/README.md` — only if a production change moves gcd's
  tree (golden regeneration rides in the same commit).
