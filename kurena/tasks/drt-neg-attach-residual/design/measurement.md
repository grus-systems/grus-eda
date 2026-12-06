# drt-neg-attach-residual — Measurement

## Postures

| Leg | Test | Posture | Role |
|---|---|---|---|
| picorv32 s4 | `test_unrouted_probe_picorv32_s4` | `s4_leg_for` (`res_hist_step=4`, `RipupMode::Displacer`) | **primary** — the 458-pin residual |
| gcd s4 | `test_unrouted_probe_gcd_s4` | same | secondary — 3-pin residual, cheap control |
| picorv32 default | `test_unrouted_probe_picorv32` | `leg_for` steered (`BothParties`) | non-regression — must stay byte-identical |
| gcd default | `test_unrouted_probe_gcd` | same | non-regression |

All four are `#[ignore]`d probe legs — run explicitly with
`-- --ignored --nocapture`, serial, attended.

## Commands

Baseline (main checkout, `dev`, before worktree changes):

```sh
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/picorv32/runs/\
picorv32.drt.neg-attach-residual.baseline.s4.log
```

(same shape for `test_unrouted_probe_gcd_s4` →
`tests/designs/gcd/runs/gcd.drt.neg-attach-residual.baseline.s4.log`;
the two default legs extract their `== attach crosstab ==`
sections into `*.neg-attach-residual.default.log`.)

Post-change legs: same commands in the worktree, output to
`*.neg-attach-residual.s4.log` / `*.default.log` under
`tests/designs/*/runs/` (gitignored scratch). Committed
extracts are copied to `tests/designs/*/` only from green
runs.

## Expected baseline literals (Step-0 gate)

picorv32 s4 (`tests/drt.rs` ~4407–4448):

- `unrouted = 790` nets; probe pins sum 2,431.
- `xt.cells[("neg_attach_stub","empty")] = 458`;
  `neg_wave` 1,325, `neg_wave_obs_frontier` 90,
  `neg_wave_unattributed` 19, `geom_met3_bridge` 466,
  `geom_pocket` 73.
- `refusal_skips`: `not_in_tree` 2,782, `foreign_gate_off`
  882; `refusal_pin_skips`: 456 / 458; `offer_blk blk_net`
  471.
- Crosstab aggregates (from the committed
  `picorv32.drt.neg-wave-frontier-clean.s4.log`):
  `offer-dominant clean_miss` 458; `offer-nodes` clean_miss
  1,118 / foreign 1,946 / clean_tree 0 / immovable 0 /
  none 0; `traj` n_clean 6,288 / n_prov 1,058 / n_refused
  1,387 / n_notatt 266.
- `wb|`/`wx|`/`we|`/`wd|`/`wp|` literals as pinned at
  ~4435–4513 (`ext_windows=3`, `ext_owners=3169`,
  `ext_moved=2531`, `ext_recommitted=523`, `ext_failed=115`,
  `commit 9..20`, `wall_classes=[453,203,0,54,0,34]`,
  `nopath0=360`, `partial=81`, `unattributed_pins=366`,
  `buckets=[1607,78,0,0,0,288,0,0]`).

gcd s4: `unrouted = 10`, `neg_attach_stub` cells = 3,
`blk_net` = 3 (verify against the live pin at run time —
transcribe from the leg output, not this doc).

Any baseline drift → stop, report, re-derive. Never re-pin a
baseline silently.

## Metrics reported (docs/results.md)

Per posture, before/after (after = post-Phase-B if shipped,
else = Phase-A confirmation of no move):

- `neg_attach_stub` pins/nets (the target metric).
- Total unrouted nets + per-class cells (`neg_wave*`,
  `geom_*`) — the non-regression read.
- `route_ms` (printed per leg) — Phase-B cost.
- `WE|`/`WX|` deltas on displacer legs (window activity).
- DRC findings + antenna metrics on emitted DEFs vs the
  baseline DEFs (standing E6 convention; report deltas, not
  just absolutes). DRC instance deltas are disclosed under
  the **same rule** on both sides of the comparison, per the
  card-#135 standard — name the rule/filter applied so the
  before/after sets are comparable.
- Determinism: two separate-process `route_digest`s per
  changed posture — must be identical.

## Artifact rules

- `runs/` dirs and `*.log` scratch stay gitignored; only the
  extracted `*.drt.neg-attach-residual.*.log` sections are
  committed, and only from green runs.
- `route_ms` comparisons are same-machine, serial, attended —
  never parallel legs.
- picorv32 s4 legs are ~45 min each; budget Step 0 (2 legs)
  + Step 2 (2 legs) + optional Step 5 (2 legs) accordingly.
