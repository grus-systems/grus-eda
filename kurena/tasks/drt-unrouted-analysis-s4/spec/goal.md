# drt-unrouted-analysis-s4: root-cause decomposition of the s4+displacer residual

`drt-unrouted-analysis` (v0.16.1) built `drt::probe::probe_unrouted`
— a post-pass that classifies every finally-unrouted pin into
named root-cause classes (geometric vs negotiation subclasses) —
but only ran it on the **steered-default** posture. Since then the
quality frontier moved: `--res-hist-step 4 --ripup-mode
displacer` (s4) routes picorv32 to **unrouted=1,452** vs the
default 1,814 (−20 %, `docs/results.md` 2026-12-04), and gcd to
53 vs 70/80. The decomposition of *that* residual does not exist —
and it is the number that decides the next mechanism ticket
(negotiation/ordering work vs access/attach geometry work are
opposite investments).

## Scope

1. **s4 probe legs**: add `test_unrouted_probe_picorv32_s4` (and
   `test_unrouted_probe_gcd_s4`) to `crates/grus-eda-core/tests/drt.rs`
   — route with `MazeConfig { res_hist_step: 4, ripup_mode:
   RipupMode::Displacer, ..leg.cfg }` (the `route_with` pattern in
   `test_displacer_ripup_divergence`), then `probe_unrouted` +
   `probe_report_lines`/`attach_crosstab_lines`. `--ignored`
   release legs, same shape as the existing probe tests. Pin the
   measured class counts as literals once measured (the established
   pin-after-measure pattern), including zeros.
2. **Compare postures**: table the s4 decomposition against the
   steered-default pins (`neg_attach_stub` 1,077 / `neg_wave`
   1,477 / `geom_met3_bridge` 466 / `geom_pocket` 73 pins on
   1,814 nets) — which classes the displacer/res-hist posture
   already rescued, which persist unchanged (the true floor
   candidates), and whether any class *grew*.
3. **Name the next mechanism**: per dominant residual class,
   record which mechanism family it argues for (negotiation
   attach-stub → ordering/rip-up; `neg_wave` → wave/path cost or
   reach; `geom_*` → access/attach geometry). This is analysis —
   recommendations are named residuals, not implementation.

## Hard constraints

- **Analysis-only**: `probe_unrouted` is a post-pass; the route
  path must not change. picorv32 s4 DEF sha256 must remain
  `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`
  and unrouted=1,452; gcd s4 unrouted=53.
- Any probe-side instrumentation stays observational (no route
  behavior change); if a small probe.rs gap needs filling, it must
  not alter `route_db`/occupancy inputs.
- Long legs in the **main checkout** `runs/` dirs or the test
  harness (which already routes in-process) — never `.kurena/wt/`
  for detached legs (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/tests/drt.rs` (new probe legs + pins)
- `crates/grus-eda-core/src/drt/probe.rs` (only if a small
  observational gap exists)
- `docs/results.md`, `docs/e6-drt.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
