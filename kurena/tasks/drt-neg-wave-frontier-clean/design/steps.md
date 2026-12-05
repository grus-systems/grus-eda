# drt-neg-wave-frontier-clean — Steps

Ordering mirrors `drt-neg-wave-residual` / `drt-blocker-ext-w4`:
**baseline capture first** in the main checkout (`dev` is the
same routing tree as this worktree's base), then Phase A in
two commits — records (output-invariant, verify-green) then
census+pins (gated on attended legs) — then the decision gate,
then conditional Phase B, re-measure, docs.

**Compile-order constraint (read before Step 2):** the census
change grows `WP_BUCKETS` 5→8, which changes
`WaveResidual.buckets`/`cause_buckets` to `[usize; 8]`. The
two pinned asserts (`tests/drt.rs` ~3774 gcd s4, ~3966
picorv32 s4 — both `#[ignore]`d but still compiled) must be
rewritten in the same edit or the test crate does not
compile. Correct values are only known after the attended
legs run, so **the census code and its pinned literals land
in ONE commit after measurement** — the legs run from the
working tree with placeholder literals, print the true
`WX|`/`WD|`/`WI|` numbers, and the asserts go red by design
on that run. A final-green re-run then proves the pins.

Post-change legs run **attended in the worktree** —
`approve = "on_pass"` merges and deletes the worktree after
verify+review, so no leg may still be in flight (kurena#39).
Output teed to the **main checkout**
`tests/designs/<d>/runs/drt-neg-wave-frontier-clean/`
(gitignored); committed `.log` extracts copied into the
worktree before merge can fire.

## Step 0 — baseline capture (pre-change, main checkout `dev`)

`dev` in the main checkout is the same commit as this
worktree's HEAD minus the spec/design docs — routing code
identical. Run **before** touching code; tee to
`tests/designs/<d>/runs/drt-neg-wave-frontier-clean/`:

- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
  (~10–15 s route + probe)
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
  (~45 min route + probe; emits DEF via `emit_leg`, pins
  `PICORV32_S4_ROUTE_DIGEST`/`PICORV32_S4_DEF_XXH3`,
  `wr.buckets = [1607, 78, 0, 288, 0]` — **288, not the
  spec's stale 344**; see overview.md "Baseline
  discrepancy")

Expected literals (fail ⇒ baselines invalid, stop): gcd s4
`route_digest=0xb3eefae28e7839d1`, unrouted 12/23,
`WE| windows=3`, `WX| frontier_clean=1`; picorv32 s4
`route_digest=0x563453930385593c`, unrouted 790/2431,
`WE| windows=3`, DEF `xxh3=0x8e0e722dd396bd71`,
`WX| frontier_clean=288`. Copy each leg's printed `def=…`
file to `runs/drt-neg-wave-frontier-clean/<d>.s4.pre.def`
immediately (the `$TMPDIR` file is per-pid).

`test_unrouted_probe_gcd` is non-ignored — green inside the
verify suite; run explicitly for the baseline log anyway.
Default picorv32 legs are covered by verify/non-regression
controls later (BothParties gate makes the records
route-invisible there; skip a dedicated baseline to save
~50 min — the post legs' pinned literals are the evidence).

## Step 1 — Phase A records (output-invariant)

Commit 1 (`add:` — observational record surface).

`maze.rs`:

- `RoundOutcome`/`RoundDiag` private types near `NetRun`
  (~4190); `NetRun` gains `last_round: RoundDiag` (init in
  `NetRun::new`).
- `extend_once` (~4396): accumulate `stale`/`settled`/
  `cost_blocked`/`cost_clean`/`relaxed`/`skipped_tree` in the
  PQ loop (`pops`/`cost_calls` locals already exist ~4486);
  snapshot `pq_remaining`/`seed_nodes`; set `last_round` on
  all three exits (`Exhausted` on `found == None` ~4583,
  `Connected` on backtrack success ~4603,
  `BacktrackOverflow` on guard exhaustion ~4611).
  **Signature unchanged.**
- `WaveDeathKind`/`WaveDeath`/`PocketWall` public types near
  `WavePinDiag`/`UnroutedNet` (~250–310); `UnroutedNet` gains
  `pub wave_death: Option<WaveDeath>` after `wave_pins`.
- `WavePinDiag` gains `attach_reached`/`attach_unreached`/
  `attach_frontier`/`wall_hops`/`pocket` (still `Copy`).
- Postmortem (~4846–5073): read `run.last_round`; on
  `Exhausted` compute the `R`/`seen`/`U` partition (comp BFS,
  boundary multi-source `pocket_dist` BFS — model.md §4)
  once per death; per-pin pre-pass fills the five new fields
  (complete counts, not the examined prefix); after the pin
  loop build `pocket_walls` (bounded per-comp first-hit
  scan); assemble `WaveDeath`; pass to `fail` as new arg.
- `fail` closure (~4664): signature gains `wave_death`;
  `UnroutedNet` literal gains the field; other `fail(` sites
  (~4683, ~4721, ~4747, ~5082) pass `None`; `stub_blocked`
  ctor (~5343) adds `wave_death: None`.
- `IterStat` (~375) gains `pub wave: WaveIterStat`; new
  `WaveIterStat` with the full `Clone, Copy, Debug, Default,
  PartialEq, Eq` derive set `IterStat` carries; both
  `NetOutcome::Failed` branches (~7950, ~8255) accumulate it;
  `iter_stats.push` (~8366) carries it. `route_digest`
  unchanged (wave excluded).
- `net_outcome_bytes`/`unrouted_bytes` (~4051/~4083): add
  `wave_death` bytes honestly (the `vec_bytes` chain at
  ~4065–4068 gains the field).
- `drt.rs` pub use (~23–29): export `WaveDeath`,
  `WaveDeathKind`, `PocketWall`, `WaveIterStat`;
  `tests/drt.rs` import list (~1399 area) gains them.

`probe.rs`: **no changes** — `u2.blockers` clone unaffected;
`wave_death`/new pin fields ride inside `UnroutedNet` unused
on the probe path.

`main.rs` (bin): **no changes** — `unrouted_blockers` reads
`u.blockers` `(layer, kind)` only.

`tests/drt.rs` — mechanical fixes only in this commit:

- One `IterStat` literal exists (`test_route_digest_covers_
  iter_stats`, ~4602) and lists all fields explicitly — add
  `wave: WaveIterStat::default()`.
- No `UnroutedNet`/`WavePinDiag` literals exist test-side —
  tests only read fields; the only construction sites are the
  `fail` closure (~4668), the `stub_blocked` arm (~5343), and
  the postmortem `diag` (~4967), all covered above.
- The 5-bucket census is **unchanged** in this commit — the
  new pin fields are unread until Step 3.

## Step 2 — Phase A verification (records only)

- `cargo test --workspace --profile verify` — every
  non-ignored leg green **unchanged** (digest/DEF/class
  literals reproduce v0.18.12 exactly; `RouteDb`/`IterStat`
  `PartialEq` now cover the new fields — deterministic
  construction is itself under test).
- `cargo clippy --workspace --all-targets -- -D warnings`.
- gcd s4 leg in the worktree — cheap; every literal must
  reproduce (census not yet re-bucketed, so `WX|` lines are
  unchanged; `wave_death` populates silently).
- Commit is Step 1's; this step is the gate.

## Step 3 — Phase A census code (working tree, uncommitted)

`tests/drt.rs`:

- `WP_BUCKETS` 5→8 + `wave_pin_bucket` reclassified per
  model.md §8 (`reached_attach`, redefined `frontier_clean`,
  new `pocket_clean`, `other_clean` catch-all);
  `WaveResidual.buckets`/`cause_buckets` → `[usize; 8]`.
- Rewrite the two `wr.buckets` asserts (~3774, ~3966) as
  8-element arrays with **placeholder zeros** — they compile,
  they will fail on the measurement run, and the true values
  get pinned in Step 5. (Alternative: `vec![…]` comparison —
  same effect; pick one and keep it.)
- `wave_residual_census` gains `WD|` aggregates (`deaths`,
  `exhausted`, `backtrack`, `reached_attach_pins`,
  `attach_frontier_pins`, `wall_hops` histogram,
  `pocket_walls` kind counts + unattributed-Net-owner join
  vs the ext/attach universe) and `WI|` per-iteration lines
  from `iter_stats[].wave`.
- Assert the model.md §9 structural invariants every leg:
  `wave_death.is_some() == !wave_pins.is_empty()`;
  `kind == Exhausted`; `pq_remaining == 0`;
  `attach_reached == 0`; `attach_frontier > 0 ⇒
  arcs_blocked > 0`; `pocket_clean` ⇒ `wall_hops ≥ 2`.

Do **not** commit yet — literals are placeholders.

## Step 4 — Phase A measurement legs (attended, working tree)

Run in the worktree, teed to the main-checkout `runs/` dir
(per `measurement.md`). Serial order — gcd first (cheap,
validates the census end-to-end before the 45-min leg):

- `test_unrouted_probe_gcd_s4` (~15 s) — expect green on all
  route literals; census lines print; `wr.buckets` assert
  red on placeholders only.
- `test_unrouted_probe_picorv32_s4` (~45 min) — primary
  evidence: `WD|`/`WI|`/`WX|` lines, `wall_hops`
  distribution, `PocketWall` kind/owner census + overlap.
- picorv32 default+steer `--exact` pair + gcd default —
  non-regression record (`wave_death` records populate but
  routes must reproduce v0.18.12 literals; their
  `wr.buckets` asserts also go red on placeholders — harvest
  those numbers too if the legs print them).

Extract numbers, apply the **decision.md gate** (C0/C1/C2/C3)
— record branch + numbers in the `docs/results.md` draft.
Copy committed `.log` extracts into `tests/designs/<d>/`
**before** any merge can fire.

## Step 5 — pin literals + commit census

- Fill both `wr.buckets` asserts (and any other census
  aggregate literals the legs pin — check `WX|` bucket lines,
  `cause_buckets` consumers) with the measured values.
- `cargo test --workspace --profile verify` green;
  `cargo clippy --workspace --all-targets -- -D warnings`.
- Commit 2 (`test:`/`add:` — census surface + pinned
  literals; the `WX|` before/after bucket migration IS the
  census-correction evidence).
- **Final-green legs**: re-run gcd s4 (cheap) and picorv32
  s4 (~45 min) — every literal including the new census
  aggregates must reproduce identically (determinism + pin
  proof). If C3/C1-only these are the final measurement
  legs; skip to Step 9.

## Step 6 — Phase B implementation (conditional, C2 only)

Only if the gate selects C2. Commit 3 (`fix:` — the behavior
change; version bump in Step 10's commit).

- `route_prepared` wave-side ext union (~8530–8540):
  additionally iterate `u.wave_death.pocket_walls[*].wall`
  for kind-2 (`Net`) owners, resolved via `net_idx`, into the
  same `wave` `BTreeSet` — `attach_set`/`ExtFire`,
  `ext.retain(routes[i].is_some())`, `pre_hash`, window cap
  (`ext_windows < ATTACH_EXT_MAX_WINDOWS`, `displacer` gate),
  and `cap` extension all unchanged. `unrouted` at ~8531 is
  the just-finished iteration's failed set (bound ~7724,
  filled ~8459) — `wave_death` rides the same records as
  `u.blockers`, so scope is identical.
- `ExtOwnerOutcome`: optionally add `pocket_src: bool`
  (additive; `wave_src` stays true for pocket-wall owners —
  decide at implement, keep deterministic; `attach_src`/
  `wave_src` semantics at ~8763 unchanged for existing
  owners).
- Quick gates: `cargo test -p grus-eda-core --lib drt::maze`,
  clippy. The s4 literal asserts will fail until Step 7
  re-pins — run anyway to catch non-s4 regressions; default
  legs must stay green (BothParties gate makes C2
  unreachable).

## Step 7 — re-measure all postures (worktree, attended)

Same legs as Step 0/4, post-change. Copy committed `.log`
extracts before merge can fire.

- s4 legs — route_digest/DEF xxh3/unrouted/class/census
  literals move **only where C2 legitimately fires**
  (displacer s4); C1-only ⇒ everything byte-identical.
- Default legs — literals must NOT move; `wave_death`
  records populate but are write-only.
- Acceptance gate vs v0.18.12 baselines: picorv32 s4 unrouted
  nets **≤ 790** (must not increase), pins/class recounts
  recorded; gcd s4 unrouted nets ≤ 12 unless justified;
  defaults non-regressed. Any unrouted-net increase ⇒ C2
  kill condition — revert to C1 before re-pinning.
- Re-pin moved literals only where routes legitimately
  moved; re-run affected legs for green.

## Step 8 — determinism + DRC/antenna

- Determinism: s4 legs' `route_digest`/DEF-xxh3 reproduce
  across repeated post-change runs; `test_maze_determinism{,
  _picorv32}`, `test_unrouted_probe_deterministic_gcd`,
  `test_emit_determinism` green (`RouteDb`/`IterStat`
  `PartialEq` cover the new fields).
- DRC: `grus-eda drc --tlef <…> --lef <…> --def <pre|post>
  --reference tests/designs/<d>/<d>.drc.reference.json
  --json <out>` on Step-0 pre DEFs and post-change DEFs, both
  designs; compare `findings_total` per rule + antenna vs
  same-posture pre DEF. C1-only ⇒ DEFs byte-identical ⇒
  digest equality is the proof; spot-run one design for the
  record. C2 ⇒ disclose any same-rule instance growth on
  legitimately changed routes.

## Step 9 — prove-red (AGENTS §7.7)

- **Phase A records**: break a counter on purpose — e.g. drop
  the `attach_frontier` increment or the `pocket_dist` BFS —
  run **gcd s4**: the new census lines must change (bucket
  totals/`wall_hops` shift) while every route literal stays
  green, proving the census reads the record and the record
  is observational. Restore, re-run green. Record both runs.
- **C2 fix** (if shipped): disable the pocket-wall union →
  gcd s4 (or picorv32 s4) `route_digest` must revert toward
  the C1 literal — proving the union is what moves the
  route. Restore, re-run green.

## Step 10 — docs + version + extracts

- `docs/results.md`: dated entry — mechanism with numbers
  (`WD|`/`WI|`/`WX|`/`wall_hops`/pocket-wall census), decision
  branch (C0/C1/C2/C3) + gate numbers, before/after tables
  (unrouted nets/pins, class recounts, `frontier_clean` →
  `pocket_clean` migration, route_digest/DEF xxh3, DRC/
  antenna), prove-red, what ran vs not. **Reconcile the
  344-vs-288 baseline explicitly.**
- `docs/e6-drt.md`: §7 probe/root-cause + unrouted taxonomy
  gains `wave_death`/`WavePinDiag` pocket fields/
  `IterStat.wave`; the wave-death postmortem paragraph
  gains the `R`/`seen`/`U` partition and the corrected
  frontier definition.
- `docs/e6-negotiation.md`: rip-up section — pocket-wall
  attribution (only if C2 ships; else the named residual
  with evidence pointer).
- `docs/status.md`: E6 row residual figures post-measurement;
  header "Last updated" per convention.
- Committed `.log` extracts per convention:
  `tests/designs/gcd/gcd.drt.neg-wave-frontier-clean.{s4,
  default}.log`,
  `tests/designs/picorv32/picorv32.drt.neg-wave-frontier-clean
  .{s4,default-steer}.log` (trim to legs actually re-run;
  include `WD|`/`WI|`/`WX|` sections).
- `Cargo.toml` `[workspace.package] version` 0.18.12 →
  **0.18.13** (patch — observational census surface + possible
  bounded fix) in the last code commit.
- Re-pin moved literals only where routes legitimately moved
  (C2); C1-only ⇒ no route literal moves (Phase-A proof).
  Update stale doc-comments citing old bucket counts
  (AGENTS §7.8).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `RoundDiag`,
  `extend_once` counters, `WaveDeath`/`PocketWall`,
  postmortem partition, `WavePinDiag` fields, `IterStat.wave`,
  `fail` signature, memory census
- `crates/grus-eda-core/src/drt.rs` — pub use exports
- `crates/grus-eda-core/tests/drt.rs` — 8-bucket census,
  `WD|`/`WI|` lines, structural invariants, literal re-pins
- `crates/grus-eda-core/src/drt/probe.rs` — **no changes**
  (only if pairing needs new fields — not expected)
- `crates/grus-eda-core/src/bin/` (or wherever the CLI bin
  lives) — **no changes** (`unrouted_blockers` reads
  `u.blockers` only)
- `Cargo.toml` — version bump (Step 10)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `tests/designs/{gcd,picorv32}/*.drt.neg-wave-frontier-clean.*.log`
- `kurena/tasks/drt-neg-wave-frontier-clean/design/` — these docs

Leg artifacts under `tests/designs/*/runs/drt-neg-wave-frontier-clean/`
are gitignored scratch in the **main checkout** — not part of
the commit.
