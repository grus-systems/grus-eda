# drt-neg-wave-residual — Steps

Ordering mirrors `drt-neg-wave-blockers`: **baseline capture
first** — this HEAD is pre-change and `dev` in the main
checkout is the same tree, so the legs run there (kurena#39:
detached legs belong in the main checkout's `runs/` dirs,
which survive merges; the worktree's `runs/` dies with it).
Baseline legs reproduce the pinned v0.18.10 literals and emit
the DEFs the DRC comparison needs. Then Phase A (observational
records + census) in the worktree — output-invariant, verified
by "nothing moves" — then the attended measurement legs that
feed the decision gate, then conditional Phase B, re-measure,
docs.

Phase A alone is **output-invariant by construction**: the new
records are written on failure/commit paths and read only by
the test census — no routing decision consumes them. Every
existing literal must hold after Phase A; that is itself a
verification step (Step 3).

Post-change legs run **attended in the worktree** —
`approve = "on_pass"` merges and deletes the worktree after
verify+review, so no leg may still be in flight (kurena#39).
Output teed to `tests/designs/<d>/runs/drt-neg-wave-residual/`
(gitignored); committed `.log` extracts copied in before merge
can fire. Test binaries resolve designs via
`CARGO_MANIFEST_DIR/../../tests/designs` — the seeded worktree
copy is correct (same inputs).

## Step 0 — baseline capture (pre-change, main checkout `dev`)

`dev` in the main checkout is the same commit as this worktree's
HEAD minus the spec/design docs — routing code identical, so the
legs reproduce the pinned v0.18.10 literals. Run **before**
touching code; save DEFs and leg output under
`tests/designs/<d>/runs/drt-neg-wave-residual/` (gitignored
scratch in the main checkout):

- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
  (~20–35 min route + probe; emits DEF via `emit_leg`, pins
  `PICORV32_S4_ROUTE_DIGEST`/`PICORV32_S4_DEF_XXH3`,
  `neg_wave` = 1,406 pins, WB| census literals)
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32 -- --ignored --nocapture`
  (steered-default; pins `PICORV32_*` default literals)
- `test_unrouted_probe_gcd` is **not** ignored — runs in the
  normal suite; run explicitly for the baseline log anyway.

Copy each leg's emitted DEF to
`tests/designs/<d>/runs/drt-neg-wave-residual/<d>.s4.pre.def` /
`<d>.default.pre.def`; tee stdout to
`<d>.drt.neg-wave-residual.{s4,default}.pre.log`. These DEFs
feed the DRC comparison.

If a baseline leg fails to reproduce the pinned v0.18.10
literals, stop — the baselines are invalid.

## Step 1 — Phase A records (output-invariant)

Commit 1 (`add:` — observational record surface; no version
bump yet — see Step 9; precedent `1e41803`/`b8aef77` shipped
unattributed-to-bump observational work inside the ticket).

`maze.rs`:

- Add `WavePinDiag` beside `WaveBlocker`/`UnroutedNet` (~231)
  with the model.md §2 doc; `UnroutedNet` gains
  `pub wave_pins: Vec<WavePinDiag>` (~261) with field doc
  (populated only by the wave-death postmortem; alignment =
  `NoPath` subsequence of `failed`).
- Postmortem (~4786–4875): build a `WavePinDiag` per iterated
  pin — `pin = g.pin_nodes[pi].0`, `attach_nodes = ids.len()`,
  counters incremented at the existing `seen[v]` / `seen[to]` /
  `edge_cost` / push sites per model.md §2 "examined"
  semantics; `break 'nodes` unchanged. Collect into
  `wave_pins`, pass to `fail` as the new 4th arg (~4879).
- `fail` closure (~4499): signature gains
  `wave_pins: Vec<WavePinDiag>`; `UnroutedNet` literal gains
  the field; the four other `fail(` sites (~4516, ~4553,
  ~4578, ~4892) pass `Vec::new()`; `stub_blocked` ctor
  (~5153) adds `wave_pins: Vec::new()`.
- `unrouted_bytes` (~3921) / `net_outcome_bytes` (~3890): add
  `vec_bytes(&x.wave_pins)` / `vec_bytes(&unrouted.wave_pins)`
  with honest comments.
- Route identity: extract `route_digest`'s per-net encoding
  (~8767–8799) into `put_net_route(buf, &NetRoute)`; add
  `net_route_hash(&NetRoute) -> u64`; `route_digest` calls the
  helper — digest output must be **byte-identical** (verify by
  existing digest-pinned tests staying green).
- Extension-window census types: `BlockerExtReport`,
  `ExtOwnerOutcome`, `ExtOutcome`, `WallClass`, `ExtFire`
  (private) per model.md §3, placed near `RouteDb`/`UnroutedNet`.
- `RouteDb` (~918): `pub blocker_ext: Option<BlockerExtReport>`
  with doc; route_db literal (~8619) gains the field.
- `route_prepared`: `last_commit = vec![0u32; n]` +
  `ext_fire: Option<ExtFire>` beside `attach_ext_done`
  (~7526); `last_commit[i] = it` at both commit sites
  (~7721, ~8025); inside the `!ext.is_empty()` arm (~8318)
  populate `ExtFire` (attach-set clone before `ext.extend`,
  owners after `retain`, `pre_hash` pass over `routes`);
  exit-time classification block between ~8486 and ~8488
  (before `patch_net_min_area`) building `blocker_ext`.
- `drt.rs` pub use (~23–27): add `WavePinDiag`,
  `BlockerExtReport`, `ExtOwnerOutcome`, `ExtOutcome`,
  `WallClass`.

`probe.rs`: **no changes** — `u2.blockers` clone unaffected;
`wave_pins` rides inside `UnroutedNet` unused on the probe
path (probe-occupancy diags are not evidence for the real
run).

`main.rs`: **no changes** — `unrouted_blockers` reads
`u.blockers` `(layer, kind)` only; `wave_pins`/`blocker_ext`
are not printed (byte-identical CLI).

`tests/drt.rs` — mechanical fixes only in this commit:

- `UnroutedNet` literal constructors (unit tests, fixtures):
  add `wave_pins: Vec::new()` — the struct has no `Default`
  derive, so the field is required.
- `RouteDb` literals: `blocker_ext` covered by
  `..Default::default()` (`RouteDb` derives `Default`).
- Any `blockers:` vec literals unaffected (field type
  unchanged).

## Step 2 — Phase A census assertions (observational, pinned)

Make the attribution reproducible in-suite — the acceptance's
"names the mechanism with numbers" evidence, committed:

- Extend `wave_blocker_census` (~2873–2997) or add a sibling
  `wave_residual_census` printing new lines (keep `WB|` lines
  unchanged so committed extracts stay comparable):
  - `unpaired` decomposition: per unrouted net —
    `nopath0` (no `NoPath` pins) / `all_unattributed`
    (`wave_pins` non-empty, `blockers` empty) /
    `partial` (`0 < blockers.len() < nopath`).
  - `wave_pins` bucket histogram overall and per probe cause
    (join `WavePinDiag` to `ProbePin.cause` via the
    `NoPath`-subsequence rank walk — same alignment rule as
    `wave_rank`, replicated or factored).
  - ext-window census: `blocker_ext.owners` outcome counts
    (moved/recommitted/failed, `commit_iter` histogram),
    `surviving_walls` class counts overall and restricted to
    owners named by paired `neg_wave` `wave_evidence`.
- Pin the cheap invariants as asserts in the s4 legs:
  `wave_pins.len() == 0 || == #NoPath`; `attributed count ==
  blockers.len()`; `blocker_ext.is_some()` on s4 /
  `.is_none()` on default legs.
- Pin aggregate literals (unpaired split, bucket totals,
  owner outcome counts, wall class counts) after the Step-4
  measurement — they are the Phase-A deliverable; post-fix
  values re-pin in Step 9 where routes legitimately moved.

## Step 3 — Phase A verification (no route may move)

- `cargo test --workspace --profile verify` — every non-
  ignored leg green **unchanged** (the strongest Phase-A
  proof: `test_unrouted_probe_gcd`, `test_maze_determinism*`,
  emit determinism all pin literals that must not move).
- `cargo clippy --workspace --all-targets -- -D warnings`.
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture` in the
  worktree — cheap leg; every literal must reproduce v0.18.10
  values exactly **plus** the new census lines must appear
  (record shape cannot move routes).
- Commit Phase A.

## Step 4 — Phase A measurement + decision gate (attended)

Run the s4 measurement legs in the worktree, teed to
`runs/drt-neg-wave-residual/`:

- `test_unrouted_probe_picorv32_s4` (~20–35 min) — the primary
  evidence: owner moved/recommitted/failed split, surviving-
  wall classes, unpaired-gap decomposition, `neg_attach_stub`
  migration crosstab.
- `test_unrouted_probe_gcd_s4` — cheap cross-check (its
  extension also fires; literals already green from Step 3,
  census lines add the numbers).
- Default legs (`picorv32`, `gcd`) for the no-regression
  record — expect byte-identical routes (`blocker_ext ==
  None` asserted).

Extract the numbers, apply the **decision.md gate**, and
record the branch (B1/B2/B3/B4) + numbers in `docs/results.md`
draft. Copy leg `.log` extracts into
`tests/designs/<d>/` **before** any merge can fire.

If B4 (named residual): skip to Step 7 — the Step-4 legs are
the final measurement; Step 6 degenerates to confirming the
default legs (already run) and determinism.

## Step 5 — Phase B implementation (conditional)

Only if the gate selects B1/B2/B3. Commit 2 (`fix:`/`add:` —
the behavior change; version bump here or in Step 9's commit,
per Step 9).

- **B1**: `attach_ext_done` → window counter
  (`ext_windows < 2`); on each window's final hard iter,
  rebuild the ext union from the fresh `unrouted` records +
  current attach census and fire again if non-empty.
  `ExtFire`/`blocker_ext` generalize: `owners` becomes
  per-window (Vec per window or flattened with `fired_iter`
  per owner — decide at implement; keep deterministic order).
  Update `RouteDb::iterations`/`blocker-ext` docs and the
  `ATTACH_EXT_SOFT_ITERS` doc for the ×2 bound.
- **B2**: retain the ext set for the window; order each
  window iteration's `bad` by the chosen fixed rule
  (ext-first or victims-first, then join index). One rule,
  documented; the other ordering is the implicit control —
  if measurement can't distinguish, prefer the ordering that
  reduces `neg_wave` on picorv32 s4 without regressing
  unrouted nets.
- **B3**: only after the offer-class crosstab names the
  dominant class; bounded to the attach path per
  decision.md.

Quick gates after implementing: `cargo test -p
grus-eda-core --lib drt::maze`, clippy, `cargo test
--workspace --profile verify` (s4 literals will fail until
Step-9 re-pins — run anyway to catch non-s4 regressions;
default legs must stay green).

## Step 6 — re-measure all four postures (worktree, attended)

Same legs as Step 0/4, post-change. Copy committed `.log`
extracts into `tests/designs/<d>/` before merge can fire.

- s4 legs — expect route_digest, DEF xxh3, unrouted totals,
  class counts, crosstab cells, and census literals to move
  **only where the fix legitimately fires** (displacer s4).
- Default legs — route_digest/DEF xxh3/class/crosstab literals
  must NOT move (BothParties gate); `blocker_ext` stays `None`.
- Acceptance gate vs v0.18.10 baselines: picorv32 s4 `neg_wave`
  pins **< 1,406** (if B1–B3 shipped) with unrouted nets
  **≤ 1,051**; gcd s4 unrouted nets ≤ 24, `neg_wave` ≤ 18
  unless justified; unrouted totals recorded for all four
  postures, none regressed. If unrouted nets increase on any
  posture, the fix over/under-covered — stop and reconsider
  (decision.md kill conditions) before re-pinning.

## Step 7 — determinism + DRC/antenna

- Determinism: s4 legs' `route_digest`/DEF-xxh3 reproduce
  across repeated post-change runs (two processes);
  `test_maze_determinism{,_picorv32}`,
  `test_unrouted_probe_deterministic_gcd` green (full
  `AttachCensus` equality — untouched, must hold; `RouteDb`
  `PartialEq` now also covers `wave_pins`/`blocker_ext` —
  deterministic construction must hold).
- DRC: `grus-eda drc --tlef <…> --lef <…> --def <pre|post>
  --reference tests/designs/<d>/<d>.drc.reference.json --json
  <out>` on Step-0 pre DEFs (main checkout
  `runs/drt-neg-wave-residual/<d>.s4.pre.def`) and post-change
  DEFs, both designs; compare `findings_total` per rule +
  antenna counts vs same-posture pre-change DEFs. If Phase A
  only (byte-identical DEFs), digest equality is the proof —
  cite it, spot-run DRC on one design for the record.

## Step 8 — prove-red (AGENTS §7.7)

- **Phase A records**: break a counter on purpose — e.g. drop
  the `arcs_blocked` increment or the `attach_seen` count —
  run the **gcd s4** leg: the new census lines must change
  (buckets shift) while every route literal stays green,
  proving the census reads the record and the record is
  observational. Restore, re-run green. Record both runs.
- **Phase B fix** (if shipped): same approach as
  `drt-neg-wave-blockers` Step 8 — disable the fix (second
  window / ordering rule / attach change), run gcd s4 (or
  picorv32 s4 if gcd doesn't move): `route_digest` must revert
  toward the pre-fix literal — proving the change is what
  moves the route. Restore, re-run green.

## Step 9 — docs + version + extracts

- `docs/results.md`: dated entry — mechanism with numbers
  (owner moved/recommitted/failed split; surviving-wall
  classes; unpaired-gap decomposition; migration crosstab),
  decision branch taken + why, before/after tables (unrouted
  nets/pins, `neg_wave`/`neg_attach_stub`/other class
  recounts, census lines, route_digest/DEF xxh3, DRC/
  antenna), prove-red, what was/wasn't run.
- `docs/e6-drt.md`: §7 probe/root-cause + unrouted taxonomy
  gains `wave_pins`/`blocker_ext` records; blocker-ext
  paragraph gains the window-outcome census.
- `docs/e6-negotiation.md`: rip-up section — extension window
  outcome census (iterated windows if B1 ships).
- `docs/status.md`: E6 row residual figures post-measurement;
  header "Last updated" line per convention.
- Committed `.log` extracts per convention:
  `tests/designs/gcd/gcd.drt.neg-wave-residual.{s4,default}.log`,
  `tests/designs/picorv32/picorv32.drt.neg-wave-residual.{s4,default-steer}.log`
  (trim to legs actually re-run; include the new census
  sections).
- `Cargo.toml` `[workspace.package] version` 0.18.10 →
  **0.18.11** (patch — observational census + possible bounded
  fix) in the last code commit.
- Re-pin moved literals in the s4 probe legs (route_digest,
  DEF xxh3, unrouted nets/pins, class counts, crosstab cells,
  census aggregates) — copy printed values from green runs
  only, record old → new in commit message + results.md;
  update stale doc-comments citing v0.18.10 numbers
  (AGENTS §7.8).

## Ordering rationale

Baseline-first (main checkout, pre-change `dev`) for the same
reasons as `drt-neg-wave-blockers`: outputs survive the merge
(kurena#39) and the DRC comparison needs pre-change DEFs.
Phase A lands and verifies alone (Step 3's "nothing moves"
gate) so the observational record is independently checkable
and a Phase-B surprise can be bisected against known-good
records. The measurement legs run *before* any Phase-B code so
the decision gate consumes real numbers, not projections —
and so a B4 outcome needs no revert. Post-change legs run
attended in the worktree because `approve = "on_pass"` can
merge — deleting the worktree — the moment verify+review
pass.
