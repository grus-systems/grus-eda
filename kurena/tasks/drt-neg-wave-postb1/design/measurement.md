# drt-neg-wave-postb1 — Measurement

## Postures

| Leg | Test | Posture | Role |
|---|---|---|---|
| picorv32 s4 | `test_unrouted_probe_picorv32_s4` | `s4_leg_for` (`res_hist_step=4`, `RipupMode::Displacer`) | **primary** — the 1,524-pin grown `neg_wave` |
| gcd s4 | `test_unrouted_probe_gcd_s4` | same | secondary — 4-pin `neg_wave`, cheap control |
| picorv32 default | `test_unrouted_probe_picorv32` | `leg_for` steered (`BothParties`) | non-regression — must stay byte-identical |
| gcd default | `test_unrouted_probe_gcd` | same | non-regression |

All four are `#[ignore]`d probe legs — run explicitly with
`-- --ignored --nocapture`, serial, attended.

## Commands

Baseline (main checkout, `dev`, before worktree changes —
same routing tree as this worktree's HEAD `5aadb20`, spec
commit only):

```sh
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/picorv32/runs/\
picorv32.drt.neg-wave-postb1.baseline.s4.log
```

(same shape for `test_unrouted_probe_gcd_s4` →
`tests/designs/gcd/runs/gcd.drt.neg-wave-postb1.baseline.s4.log`;
the two default legs extract their probe/census sections into
`*.neg-wave-postb1.default.log`.)

Post-change legs: same commands in the worktree, output to
`*.neg-wave-postb1.s4.log` / `*.default.log` under
`tests/designs/*/runs/` (gitignored scratch). Committed
extracts are copied to `tests/designs/*/` only from green
runs.

If D2 (w4) ships: the `= 4` legs are the **same four
commands** on the bumped tree — the w4 precedent's
same-session pair is Step-0 baseline (main checkout) vs
worktree `= 4`, serial.

## Expected baseline literals (Step-0 gate)

picorv32 s4 (`tests/drt.rs` ~2502–2505, ~4775–4934 — the
post-B1 v0.18.16 pins):

- `route_digest = 0x3d563ebdfa3a9637`,
  `def xxh3 = 0x36a34e976aafe4e7`;
  `unrouted = 752` nets; probe pins sum 2,536.
- Class cells: `neg_attach_stub` 377, `neg_wave` 1,524,
  `neg_wave_obs_frontier` 79, `neg_wave_unattributed` 17,
  `geom_met3_bridge` 466, `geom_pocket` 73.
- `WB|`: paired 325 / unpaired 427; `nw_paired` 472,
  `nw_kind2_owners` 318, `nw_overlap` 111; `ext_owners` 875,
  `ext_entries` 1301, `ext_committed` 875, `ext_overlap` 224,
  `attach_universe` 1021; `rec_entries` 1793,
  `rec_kind` [457, 24, 1301, 11].
- `WE|`: windows 3; owners 3,056, moved 2,426, recommitted
  530, failed 100; commit 9..20; `wall_classes`
  [502, 222, 0, 62, 0, 89]; `wall_nw` [202, 78, 0, 21, 0, 17].
- `WX|`: buckets [1793, 78, 0, 0, 0, 288, 0, 0];
  `nopath0` 313, `all_unattr` 23, `partial` 91,
  `unattributed_pins` 366.
- `WD|`: deaths 439 all `Exhausted`; pockets 686;
  `pocket_wall_kind` [564, 2, 120, 0]; `wall_owners` 110,
  `wall_attach_overlap` 40, `wall_ext_overlap` 58,
  `wall_routed` 110.
- `AR|`: `pins` 377, all `hard`, class split per the
  committed `*.neg-attach-residual.s4.log` extract.

gcd s4: `unrouted = 10` / 12 pins; `neg_wave` 4,
`neg_wave_obs_frontier` 1, `neg_attach_stub` 3,
`geom_pocket` 4; `WB|` paired 8 / unpaired 2,
`ext_owners` 4; `WE| windows=3` owners 63 moved 61;
`WD| deaths=8`; digest `0x85ac2f39ccdef8b8`, DEF xxh3
`0xd8e88abc9f07d2a6` (verify against the live pins at run
time — transcribe from leg output, not this doc).

Any baseline drift → stop, report, re-derive. Never re-pin a
baseline silently.

## Metrics reported (docs/results.md)

Per posture, before/after (after = post-Phase-B if shipped,
else = Phase-A confirmation of no move):

- `neg_wave` / `neg_wave_obs_frontier` / `neg_wave_unattributed`
  pins (the target metrics) + `neg_attach_stub` + total
  unrouted nets/pins — the non-regression read.
- `route_ms` (printed per leg) — Phase-B cost; for D2 the
  K3 same-session delta vs Step-0.
- `WX|`/`WB|`/`WE|`/`WD|` deltas on displacer legs.
- **Phase-A tables (the deliverable)**: `NW|` class split +
  sub-axes, per-cause splits, `NW| w4` census, pre-B1 vs
  post-B1 `WX|`/`WB|`/`WE|` comparison, the explicit w4/K5
  answer, residual classification with counts.
- DRC findings + antenna metrics on emitted DEFs vs the
  baseline DEFs (standing E6 convention; report deltas, not
  just absolutes). DRC instance deltas disclosed under the
  **same rule** on both sides, per the card-#135 standard.
- Determinism: two separate-process `route_digest`s per
  changed posture — must be identical.

## Artifact rules

- `runs/` dirs and `*.log` scratch stay gitignored; only the
  extracted `*.drt.neg-wave-postb1.*.log` sections are
  committed, and only from green runs.
- `route_ms` comparisons are same-machine, serial, attended —
  never parallel legs.
- picorv32 s4 legs are ~45 min each; budget Step 0 (2 legs)
  + Step 2 (2 legs) + optional Step 5 (2–4 legs) accordingly.
