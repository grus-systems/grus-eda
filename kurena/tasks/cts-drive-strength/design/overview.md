# cts-drive-strength — Overview

Make interior clock-buffer drive-strength selection wire-geometry-aware
so long segments are driven strongly enough that wire RC stops passing
directly into arrival-time variance. One production change in
`pick_buffer` plus measurement on the committed probe harnesses.

## Evidence (committed, this repo)

`tests/designs/jpeg/cts_variance_probe_census.json` (2026-12-21,
inputs hash-pinned, verdict ok):

- jpeg arrival-deviation slope per unit wire length: **ours 0.298
  ps/µm vs TritonCTS ref 0.062 ps/µm (4.8×)**, while wire-length
  variation itself differs only 1.27× (edge stdev 31.6 vs 24.8 µm).
- Variance concentrates at tree level 2 (60.8% between-level share,
  ours B=4) — long mid-tree segments driven weakly.
- Buffer mix: ours = clkbuf_16×19 + clkbuf_8×609 (essentially all
  interior clkbuf_8); ref = clkbuf_16×513 + clkbuf_8×94 + 433 dummies.
- picorv32 control: slopes ≈ 0 on both engines (ours −0.016, ref
  +0.007 ps/µm); ours wins skew (42.3 vs 36.2 ps bound met). The
  mechanism is inert there — any change must not regress it.

`crates/grus-eda-core/src/cts/tree.rs` `pick_buffer` today:

1. Constrains interior buffers to `buf_list` = clkbuf_8/4/2 —
   `root_buf` (clkbuf_16) is reachable only at the top level, so no
   interior segment can be driven stronger than clkbuf_8 regardless of
   wire length.
2. Sizes by capacitance coverage only: `c_est` = Σ member `cap_nom` +
   `c_pf_per_um` × group bbox half-perimeter; first-cover over
   `buf_list`, weakest covering wins. Wire **resistance** never enters
   (`run_cts` already computes `WireRc::from_layer` and discards
   `r_kohm_per_um`).

## Chosen rule (detail in `rule.md`)

`pick_buffer` gains a wire-severity term: a mean per-branch Elmore
delay estimate `τ_wire = mean_i[ r′·d_i·(c′·d_i/2 + c_i) ]` over the
group's member pins (centroid distances, `WireRc` of `wire_layer`).
When `τ_wire` exceeds a calibrated threshold
(`WIRE_UPGRADE_TAU_NS`), `root_buf` joins the candidate ladder at the
strong end — clkbuf_16-class strength becomes reachable for interior
segments exactly when the wire justifies it. Capacitance coverage is
unchanged; topology, depth, dummies, and the probe harnesses are
untouched.

Why this shape: the spec's direction names "admit the strongest
configured member for long segments"; `root_buf` is already the
strongest member by the §2.8 strength-order convention, already
validated, and reusing it adds **no config/CLI surface**. The
threshold is an absolute-ns const calibrated on measured severity
histograms of all three committed designs (see `measurement.md`) —
not a fitted formula.

## Doc map

- `rule.md` — the selection rule: severity formula, threshold
  semantics, candidate admission, edge cases, pipeline interactions.
- `measurement.md` — threshold calibration, probe-harness run plan,
  results-shard entry contents, golden-regeneration rules.
- `tests.md` — unit/e2e test plan, fail-proof record.
- `steps.md` — commit sequence.
- `docs.md` — documentation update checklist.

## Expected touched paths

- `crates/grus-eda-core/src/cts/tree.rs` — `pick_buffer` rewrite,
  `WIRE_UPGRADE_TAU_NS`, `group_wire_tau_ns` helper, `run_cts`
  call-site update.
- `crates/grus-eda-core/src/cts/mod.rs` — doc comments, new tests.
- `Cargo.toml` — workspace version patch bump (0.18.26 → 0.18.27).
- `docs/e5-cts.md` — §2.5 rewrite + §2.8/§3/§4/§5/§6 updates.
- `docs/results/2026-12.md` + `docs/results.md` — before/after entry.
- `docs/status.md` — E5 row / follow-up #4 (conditional on outcome).
- `tests/designs/gcd/gcd.cts.ours.{def,report.json}` — regenerate
  **iff** the gcd tree changes (expected: no — segments are short);
  `tests/designs/README.md` artifact row follows any regeneration.
