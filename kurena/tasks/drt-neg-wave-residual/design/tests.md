# drt-neg-wave-residual — Tests

## Unit tests (`maze.rs` test module)

- `UnroutedNet` literal constructors gain `wave_pins:
  Vec::new()` (no `Default` derive on the struct);
  `RouteDb` literals take `blocker_ext` via
  `..Default::default()`.
- New asserts available cheaply on existing fixtures:
  `wave_pins.is_empty() || wave_pins.len() == #NoPath`;
  `attributed count == blockers.len()`; `pin` field equals the
  `NoPath`-subsequence pin. Add to whichever maze unit test
  already inspects `unrouted` records (e.g. near
  `test_maze_pin_collision` ~10693+).
- `net_route_hash`/`put_net_route`: the digest-pinned tests
  (`test_maze_determinism*`, probe-leg `route_digest`
  literals) prove the extracted encoding is byte-identical —
  no new unit test needed beyond a smoke assert that
  `net_route_hash(r) == xxh3` of the same encoding if a
  fixture exists; otherwise the digest literals cover it.

## Probe legs (`tests/drt.rs`)

- `wave_blocker_census` (~2873–2997): extend or sibling —
  new `WX|`/`WE|` print lines (names TBD at implement;
  `WB|` lines unchanged):
  - unpaired decomposition counts (`nopath0` /
    `all_unattributed` / `partial` nets + pin counts);
  - `wave_pins` bucket histogram (Attributed /
    AttachUnseen / NoFrontierArc / FrontierClean /
    BlockedNoHit), overall and per `RootCause`;
  - `blocker_ext` presence (`is_some` on s4, `is_none` on
    default), owner outcome counts + `commit_iter` spread,
    `surviving_walls` class counts (overall + restricted to
    paired-`neg_wave`-evidence owners).
- New `WaveCensus`-adjacent struct fields for the aggregates
  worth pinning; assert the structural invariants every leg:
  - `for u in &route.unrouted`: `u.wave_pins.is_empty() ||
    u.wave_pins.len() == nopath(u)`;
    `u.wave_pins.iter().filter(attributed).count() ==
    u.blockers.len()`;
    `wave_pins[k].pin` alignment vs `u.failed` `NoPath`
    subsequence.
  - `route.blocker_ext.is_some() == s4_posture` (extension
    fires iff displacer && non-empty ext — true on both s4
    legs today, false on defaults).
- Pinned literals (post-Step-4 measurement): unpaired split
  (637 → components), bucket totals, owner outcome counts,
  wall-class counts — copied from green runs only, old → new
  recorded in commit + results.md.
- Existing pinned literals unchanged in Phase A: unrouted
  nets/pins, class counts (`neg_wave` 1,406 etc.), WB|
  aggregates, route_digest, DEF xxh3 — **all must reproduce
  v0.18.10 exactly** (output-invariant proof). Post-Phase-B
  they re-pin only where routes legitimately moved.

## Determinism

- `route_digest` + DEF xxh3 identical across repeated runs —
  Phase A: identical to v0.18.10 baselines; Phase B: identical
  across post-change repeats (two processes).
- `test_maze_determinism`, `test_maze_determinism_picorv32`,
  `test_unrouted_probe_deterministic_gcd` green — `RouteDb`
  `PartialEq` now covers `wave_pins`/`blocker_ext`; their
  deterministic construction is itself under test.
- `AttachCensus` full-equality assertions untouched.

## DRC / antenna

- Pre vs post same-posture DEFs (Step-0 `.pre.def` vs
  post-change), both designs, `findings_total` per rule +
  antenna counts vs `*.drc.reference.json`-derived baselines.
- Phase-A-only outcome: DEFs byte-identical → digest equality
  is the proof; spot-run one design's DRC for the record.
- Phase-B outcome: disclose any same-rule instance growth on
  legitimately changed routes (acceptance allows, must be
  documented).

## Prove-red (AGENTS §7.7)

- Phase A: drop one counter (e.g. `arcs_blocked += 1`) → gcd
  s4 leg's new census lines shift (bucket totals change)
  while every route literal stays green → proves the census
  reads the record and the record is observational. Restore.
- Alternative Phase-A red: skip `wave_pins.push` →
  `wave_pins.len()` asserts fail. Either demonstrates the
  test can fail; name the choice in results.md.
- Phase B (if shipped): disable the fix → gcd s4 (or
  picorv32 s4) `route_digest` reverts toward the pre-fix
  literal. Restore, green. Record both runs.

## Suite gates

- `cargo test --workspace --profile verify` green.
- `cargo clippy --workspace --all-targets -- -D warnings`.
- Ignored s4 legs run attended in the worktree (never in the
  verify profile — they are `#[ignore]`d by design).
