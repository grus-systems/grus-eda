# drt-neg-wave-frontier-clean — Tests

## Unit tests (`maze.rs` test module)

- `extend_once` signature unchanged → the ~12 existing call
  sites compile untouched. `NetRun.last_round` is private;
  no test reads it directly.
- `UnroutedNet`/`WavePinDiag` literals exist only inside
  `maze.rs` (the `fail` closure ~4668, `stub_blocked` ~5343,
  postmortem `diag` ~4967) — tests never construct them; the
  five new pin fields and `wave_death` are filled at those
  sites. `IterStat` has exactly one test literal
  (`test_route_digest_covers_iter_stats` ~4602, all fields
  explicit) → add `wave: WaveIterStat::default()`.
- Cheap asserts available on existing fixtures: wave-death
  fixtures should show `wave_death.is_some() ==
  !wave_pins.is_empty()`, `kind == Exhausted`,
  `pq_remaining == 0`, `attach_reached == 0`. Add to whichever
  maze unit test already inspects `unrouted` records.
- `test_route_digest_covers_iter_stats` — `route_digest`
  still hashes only `attempted`/`routed`/`prov_collisions`;
  the new `wave` field is digest-invisible by design. The
  existing flip (`prov_collisions`) still proves digest
  coverage; optionally add a comment that `wave` is
  intentionally excluded (evidence record).
- Absolute/RelativeMin `iter_stats`/`unrouted` equality
  asserts (~4356–4374): `wave`/`wave_death`/new pin fields
  must construct identically across steer modes on that
  fixture — deterministic-construction coverage for free.

## Probe legs (`tests/drt.rs`)

- `WP_BUCKETS` → 8; `wave_pin_bucket` reclassified per
  model.md §8. `wave_residual_census` gains `WD|` (death
  outcomes, partition sizes, `wall_hops` histogram,
  pocket-wall kind/owner census + ext/attach overlap) and
  `WI|` (per-iteration `IterStat.wave`) print lines; `WB|`/
  `WE|` lines unchanged.
- Structural invariants asserted every leg (model.md §9):
  `wave_death.is_some() == !wave_pins.is_empty()`;
  `wave_pins` alignment with the `NoPath` subsequence;
  `attributed count == blockers.len()`; `kind == Exhausted`;
  `pq_remaining == 0`; `attach_reached == 0`;
  `attach_frontier > 0 ⇒ arcs_blocked > 0`; `pocket_clean`
  ⇒ `wall_hops ≥ 2`; redefined `frontier_clean` ⇒
  `wall_hops == 1`; `unreached_seen > 0` on `NoPath` deaths.
- Pinned literals: existing unrouted/class/digest/DEF-xxh3
  literals must reproduce **unchanged** in Phase A (the
  output-invariant proof). The two `wr.buckets` asserts
  (~3774 gcd s4, ~3966 picorv32 s4) are the exception — they
  change shape 5→8 and are pinned from the Step-4 measurement
  legs, then committed with the census code (steps.md
  compile-order constraint). C2 re-pins only where routes
  legitimately moved.
- The headline before/after: pre-change `WX| bucket
  frontier_clean=288`; post-change those pins must recount
  under `pocket_clean` and `frontier_clean` must collapse to
  its anomaly residue — the acceptance's census-correction
  evidence.

## Determinism

- `route_digest` + DEF xxh3 identical across repeated runs —
  Phase A: identical to v0.18.12 baselines; Phase B (C2):
  identical across post-change repeats.
- `test_maze_determinism`, `test_maze_determinism_picorv32`,
  `test_unrouted_probe_deterministic_gcd`,
  `test_emit_determinism` green — `RouteDb`/`IterStat`
  `PartialEq` cover `wave_death`/`IterStat.wave`/new pin
  fields; deterministic construction is itself under test.
- `AttachCensus` full-equality assertions untouched.

## DRC / antenna

- Pre vs post same-posture DEFs (Step-0 `.pre.def` vs
  post-change), both designs, `findings_total` per rule +
  antenna counts vs `*.drc.reference.json` baselines.
- C1-only outcome: DEFs byte-identical → digest equality is
  the proof; spot-run one design's DRC for the record.
- C2 outcome: disclose any same-rule instance growth on
  legitimately changed routes (acceptance allows, must be
  documented).

## Prove-red (AGENTS §7.7)

- Phase A: break a new counter — e.g. drop the
  `attach_frontier` increment or skip the `pocket_dist` BFS —
  run **gcd s4**: the new census lines must change (bucket
  totals / `wall_hops` shift) while every route literal stays
  green → proves the census reads the record and the record
  is observational. Restore, re-run green. Record both runs.
- C2 (if shipped): disable the pocket-wall union → gcd s4
  (or picorv32 s4) `route_digest` reverts toward the C1
  literal. Restore, green. Record both runs.

## Suite gates

- `cargo test --workspace --profile verify` green.
- `cargo clippy --workspace --all-targets -- -D warnings`.
- Ignored s4 legs run attended in the worktree (never in the
  verify profile — they are `#[ignore]`d by design).
