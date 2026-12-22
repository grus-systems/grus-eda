# guide-rc-model — Work sequence

Ordered steps with gates. Calibration iteration happens in steps 2–4;
the commit lands only after the pre-registered criteria are met or a
honest named residual is justified (see the closing section).

## Step 0 — Baseline staging (no code change; needs container for `surfaces`)

```bash
cargo build --release -p grus-eda
tests/designs/jpeg/guide_accuracy_probe.sh artifacts guide-spef surfaces compare
tests/designs/jpeg/guide_optimism_probe.sh artifacts extract compare
```

Purpose: stage the 11 upstream artifacts + derived SDC into
`runs/guide-accuracy-probe/`, produce the OLD-model guide SPEFs and
the routed SPEFs the calibration join needs, and confirm the harness
reproduces the committed baseline ratios (sanity: cap_ratio clock
≈1.31, slack err ≈41.5 ns — small run-to-run drift is fine, record
it). `census` is deliberately skipped in both probes at this stage —
accuracy `census` rewrites the committed census file (needed only in
step 6 as the optimism oracle), and optimism `census` would rewrite
`guide_optimism_probe_census.json` (never wanted).

Gate: optimism `compare/comparison.json` `q4_rc.cap_ratio` medians
match the committed census within noise → harness+environment sane.

## Step 1 — Implement the model skeleton (constants at neutral values)

In `parasitics.rs`:

- Factor box→`GSeg` emission into `guide_box_segs(boxes, tw, th)`
  shared by `guide_net_tree` and the density pre-pass.
- Add `GuideDensity` (private): `rho: Vec<f32>` sized
  `num_layers · nx · ny`, `mean: Vec<f32>` per layer; build in
  `estimate_guide_parasitics` before the net loop; pass `&density`
  into `guide_net_tree`.
- Add consts `GUIDE_WIRE_CAP_SCALE`, `GUIDE_VIA_CAP_PF`,
  `GUIDE_COUPLING_KAPPA` with doc comments (values TBD).
- Apply the three terms at the sites in `model.md`.

Start with α=1.0, C_via=0, κ=0 → behavior identical to today → all
existing tests stay green (the exact-cap unit tests prove the
skeleton is behavior-preserving). Commit-worthy checkpoint but do
NOT commit yet — this is the calibration baseline.

Gate: `cargo test -p grus-eda-core sta::parasitics` green;
`test_guide_parasitics_deterministic` green.

## Step 2 — Calibrate α (isolated-wire scale)

Inner loop (measurement.md): set C_via=κ=0, sweep α ∈ {1.0, 0.9,
0.8, 0.7, 0.6}; for each, rebuild + emit `/tmp/jpeg.guide.spef` +
python-join vs routed SPEF → per-net cap_ratio by class.

Pick α so that **signal** node-cap ratio lands near the routed node
share (~0.55–0.7 of current guide — i.e. routed_node/guide_new ≈
1.0 before coupling is added back). α is the node-cap correction;
κ adds the coupling on top. Expect α ≈ 0.6–0.75.

Gate: recorded α + one-line rationale.

## Step 3 — Calibrate C_via and κ jointly

With α fixed, sweep C_via (fF-scale: 0, 0.5, 1.0, 2.0 fF per implied
via) and κ (order ~1e-4 pF/µm at ρ̂=1; sweep decades then refine).
Join metric per candidate: clock cap_ratio → 1.0 target, signal
cap_ratio ≥ ~0.85 floor, and per-net ratio **spread correlates with
density** (bucket nets by mean ρ̂ — high-density bucket's ratio must
exceed low-density bucket's; that is the shaping proof).

If density shows no correlation with routed coupling per net, fall
back per model.md (net-mean density → then document failure honestly
rather than shipping uniform inflation).

Gate: chosen (α, C_via, κ) + calibration table (candidate → clock/
signal/all cap_ratio medians) recorded for the results entry.

## Step 4 — Verify shaping on picorv32 (transfer check)

Emit picorv32 guide SPEF the same way (staged
`picorv32.guiso.guide` + legalized DEF + SDC — paths in
`emit_guide_accuracy_probe.py::_grus_spef_inputs`) and join vs its
routed SPEF. Same constants, no refit. If picorv32 cap ratios land
reasonable (clock ↑, signal not ↓), proceed; if the density
normalization transfers poorly, that's a design finding — options:
per-layer mean normalization tweak, or accept jpeg-calibrated κ and
record picorv32 as named residual (accuracy probe decides non-
regression anyway in step 6).

Gate: picorv32 per-net ratios recorded.

## Step 5 — Update unit tests (tests.md)

Recompute the three exact-cap assertions, add `test_guide_via_cap` +
`test_guide_coupling_density`, rewrite `guide_caps_match` → model
invariants with measured bands. `cargo test -p grus-eda-core
sta::parasitics` green.

## Step 6 — Full fresh-leg measurement

```bash
tests/designs/jpeg/guide_accuracy_probe.sh artifacts guide-spef surfaces compare census
tests/designs/jpeg/guide_optimism_probe.sh artifacts extract compare
```

Extract every metric in measurement.md → evaluate the six
pre-registered criteria explicitly. Iterate steps 2–4 if a criterion
fails materially (each iteration = inner loop + one surfaces run).

Then `git checkout -- tests/designs/jpeg/guide_accuracy_probe_census.json`
and confirm `git status` shows no `*_census.json`, no `runs/`, no
harness diffs.

## Step 7 — Goldens + e2e (tests.md)

1. `tests/designs/generate_guide_ours_spef.sh gcd` + `picorv32`.
2. Step 9c of both `generate_ref.sh` (container) → verify only
   `guide_ours_spef` blocks moved. Committed artifacts: gcd SPEF +
   gcd reference JSON only; picorv32 outputs are git-ignored (local
   freshness).
3. Run `cargo test --release -p grus-eda-core sta` (or the verify
   lane) → re-pin `GCD_GUIDE`/`PICORV32_GUIDE`/`*_ENGINE` floors as
   measured with lineage comments.
4. Determinism: two `generate_guide_ours_spef.sh` runs → identical
   SPEF sha256.

## Step 8 — Docs + commit

- `docs/e4-guides.md` §10: new subsection documenting the three
  terms, density field, leave-one-out, calibrated constants with
  values + rationale + date, and the explicit statement that the
  model now targets routed extraction (superseding the
  OpenROAD-equivalence claim for cap values; topology claims stand).
- `docs/results/2026-12.md` entry + `docs/results.md` index update.
- `docs/status.md` E4 note if warranted.
- `Cargo.toml` 0.18.27 → 0.18.28.
- Fail-proof breaks (tests.md) recorded.
- One commit, `feat:` (behavioral fix → patch bump per 0.x rule).

## If the criteria can't all be met

Do not silently ship. In order: (a) iterate constants within the
calibrated band; (b) if shaping proves inert, try the documented
fallbacks; (c) if the whole direction underperforms, land only if
the results entry records every attempted leg and names the residual
— a disproven mechanism is still the ticket's evidence, but the
commit message and docs must say so plainly. Never tune constants
until numbers pass without recording the failed legs.
