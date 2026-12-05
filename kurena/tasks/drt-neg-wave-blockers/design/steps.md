# drt-neg-wave-blockers — Steps

Ordering mirrors `drt-neg-attach-stub`/`drt-attach-blocker-scope`:
**baseline capture first** — this HEAD is pre-change and `dev` in
the main checkout is the same tree, so the legs run there
(kurena#39: detached legs belong in the main checkout's `runs/`
dirs, which survive merges; the worktree's `runs/` dies with it).
Baseline legs reproduce the pinned v0.18.9 literals and emit the
DEFs the DRC comparison needs. Then Phase A (observational record)
and Phase B (extension union) in the worktree — two commits, the
`drt-neg-attach-stub` precedent (`1e41803` attribution /
`b8aef77` extension) — then re-measure.

Phase A alone is **output-invariant by construction**: `blockers`
is written on failure and read only by the probe, the CLI census
print, and (post-Phase-B) the extension — no routing decision
consumes it. Every existing literal must hold after Phase A;
that is itself a verification step (Step 3).

Post-change legs run **attended in the worktree** — `approve =
"on_pass"` merges and deletes the worktree after verify+review,
so no leg may still be in flight (kurena#39). Output teed to
`tests/designs/<d>/runs/drt-neg-wave-blockers/` (gitignored);
committed `.log` extracts copied in before merge can fire.
Test binaries resolve designs via
`CARGO_MANIFEST_DIR/../../tests/designs` — the seeded worktree
copy is correct (same inputs).

## Step 0 — baseline capture (pre-change, main checkout `dev`)

`dev` in the main checkout is the same commit as this worktree's
HEAD minus the spec/design docs — routing code identical, so the
legs reproduce the pinned v0.18.9 literals. Run **before**
touching code; save DEFs and leg output under
`tests/designs/<d>/runs/drt-neg-wave-blockers/` (gitignored
scratch in the main checkout):

- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
  (~20–35 min route + probe; emits DEF via `emit_leg`, pins
  `PICORV32_S4_ROUTE_DIGEST`/`PICORV32_S4_DEF_XXH3`,
  `neg_wave` = 1,499 pins)
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32 -- --ignored --nocapture`
  (steered-default; pins `PICORV32_*` default literals)
- `test_unrouted_probe_gcd` is **not** ignored — runs in the
  normal suite; run explicitly for the baseline log anyway.

Copy each leg's emitted DEF to
`tests/designs/<d>/runs/drt-neg-wave-blockers/<d>.s4.pre.def` /
`<d>.default.pre.def`; tee stdout to
`<d>.drt.neg-wave-blockers.{s4,default}.pre.log`. These DEFs feed
the Step-8 DRC comparison.

If a baseline leg fails to reproduce the pinned v0.18.9 literals,
stop — the baselines are invalid.

## Step 1 — Phase A: `WaveBlocker` record (output-invariant)

Commit 1 (`add: …`, no version bump needed yet — see Step 9 for
where the bump lands; precedent `1e41803` shipped unattributed-
to-bump observational work inside the ticket).

`maze.rs`:

- Add `pub struct WaveBlocker { pub layer: u8, pub kind: u8,
  pub owner: Option<NetId> }` beside `UnroutedNet` (~227) with the
  model.md §2 doc.
- `UnroutedNet.blockers: Vec<(u8, u8)>` → `Vec<WaveBlocker>`;
  update the field doc (kind map unchanged; `owner` semantics).
- Census site (~4849): build `WaveBlocker` — `kind` from the
  same `match`, `owner` = `Some(NetId(m))` for
  `ObsPin`/`Net`/`Pin`, `None` for `Obs`.
- `fail` closure (~4485) signature: `blockers: Vec<WaveBlocker>`;
  the four `Vec::new()` call sites and the `stub_blocked`
  constructor (~5139) follow by type inference — only the
  wave-death site constructs real records.
- `unrouted_bytes`/`net_outcome_bytes` (~3886, ~3911): unchanged
  code (`vec_bytes(&x.blockers)` re-sizes automatically); check
  the comments still describe the record honestly.
- `drt.rs` pub use (~23–27): add `WaveBlocker` to the
  `pub use maze::{...}` list — `probe.rs`, `main.rs`, and the
  test crate all name the type.

`probe.rs`:

- `ProbePin.wave_evidence: Option<(u8, u8)>` →
  `Option<WaveBlocker>`; `ProbeNet.probe_blockers:
  Vec<(u8, u8)>` → `Vec<WaveBlocker>`; doc updates.
- Pairing (~513) and classification (~548–563) read `.kind` —
  `u.blockers[wave_rank]` now yields `WaveBlocker`; the
  `unwrap_or(&u.blockers)` fallback and `ev.iter().any(...)`
  adjust mechanically.
- Import `WaveBlocker` via the existing `drt::maze` use.

`main.rs` (~3076): `for &(l, k) in &u.blockers` →
`for b in &u.blockers` / `blk.entry((b.layer, b.kind))` — output
byte-identical.

`tests/drt.rs` — mechanical type fixes only:

- `u.blockers.contains(&(0, 3))` (~2422, `test_maze_pin_collision`)
  → `u.blockers.iter().any(|b| b.layer == 0 && b.kind == 3)` —
  and strengthen it to assert the owner while here:
  `b.owner == Some(<io2's net>)` if the fixture makes that
  obvious (check the fixture's net ids first; if not, leave the
  kind assert).
- `wave_evidence == Some((0, 3))` asserts (~3025 area and any
  siblings) → compare `layer`/`kind` fields (or construct the
  expected `WaveBlocker` where the owner is known).
- `probe_blockers` asserts if any compare tuples → field reads.

## Step 2 — Phase A owner-census assertions (observational, pinned)

Make the attribution reproducible in-suite — the acceptance's
"per-pin numbers" evidence, committed:

- In `attach_crosstab_lines`/`probe_report_lines` vicinity (or a
  small dedicated printer called from the two s4 legs), emit
  `WB|`-style census lines mirroring the scratch test:
  per-(cause × kind) counts, distinct kind-2 owner count,
  overlap vs `AttachCensus.blockers` universe, top-owner table.
  Keep it print-only (like `offer-blk`) unless a count is cheap
  to pin — pin the aggregate counts (paired/unpaired nets,
  owner-set sizes, overlap size) as literals in the s4 legs;
  they are the Phase-A deliverable.
- The census reads `leg.route.unrouted[*].blockers` +
  `leg.attach.blockers` — both already in scope in the probe
  legs; pairing replicates probe.rs's `wave_rank` rule (or —
  better — reads `ProbePin.wave_evidence` which now carries the
  full record, avoiding a second pairing implementation).
- Planning-pass measured values (scratch leg, model.md §6):
  gcd s4 — 29 paired `neg_wave` pins all kind-2, 21 distinct
  owners, 4 overlapping the attach universe; full input 24
  owners / 32 entries. picorv32 s4 — 749 paired `neg_wave` pins
  (743 k2 + 6 k3), 524 distinct kind-2 owners, 174 overlapping
  the attach universe (915-owner universe); full input **953
  owners / 1,417 entries**, 246 overlapping. Pin these as the
  Phase-A literals; post-fix values re-pin in Step 9 where the
  route legitimately moved.

## Step 3 — Phase A verification (no route may move)

- `cargo test --workspace --profile verify` — every non-ignored
  leg green **unchanged** (the strongest possible Phase-A proof:
  `test_unrouted_probe_gcd`, `test_maze_determinism*`, emit
  determinism all pin literals that must not move).
- `cargo clippy --workspace --all-targets -- -D warnings`.
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture` in the
  worktree — cheap leg; literals must reproduce v0.18.9 values
  exactly (record shape cannot move routes).
- Commit Phase A.

## Step 4 — Phase B: extension union (~8258)

Commit 2 (`fix:`/`add:` — the behavior change; version bump here,
Step 9).

Inside `if !attach_ext_done && displacer`, after the existing
attach-census loop and before `ext.retain`:

```rust
// Wave-death `Net` owners on this hard iteration's unrouted
// nets — the postmortem's first-hit records name the committed
// routes that walled wave expansion (`drt-neg-wave-blockers`).
// Paired or not, `u.blockers` is the net-level record; only
// kind-2 owners are rip-up-actionable (Pin/ObsPin marks are
// fixed premarks — the port cannot move).
for u in &unrouted {
    for b in &u.blockers {
        if b.kind == 2
            && let Some(owner) = b.owner
            && let Some(&i) = net_idx.get(&owner.0)
        {
            ext.insert(i);
        }
    }
}
```

- `unrouted` is populated at ~8226 before this block; read it
  before `unrouted.clear()` (the clear is inside the
  `!ext.is_empty()` arm — `ext` is fully built first, ordering
  free).
- Update the extension's doc comment (~8243–8257): it now sources
  attach-refused census blockers **and** wave-death `Net` owners;
  the `BothParties` argument extends verbatim (a cleanly-
  committed wave blocker is likewise immortal under
  `BothParties`'s `prov`-driven `bad` — no `prov(F,B)` edge
  exists because the wave-dead net never committed — so the
  displacer gate remains the honest boundary, not a completeness
  claim).
- Update `ATTACH_EXT_SOFT_ITERS` doc (~40–52): the window now
  covers wave-death blocker owners too — decide at implement
  time whether to rename (`BLOCKER_EXT_SOFT_ITERS`) or keep the
  name with an amended doc; keeping the name minimizes diff,
  renaming is more honest. Either way update
  `RouteDb::iterations` doc (~914) which says "attach-blocker
  rip-up extension".
- Log line (~8265): `attach-ext iter={it} blockers={} failed={}`
  → report both sources, e.g.
  `blocker-ext iter={it} attach_blk={} wave_blk={} failed={}`
  (count `ext` contributions per source before union — keep two
  counters). Token rename is safe: committed `.log`s are
  historical; new extracts carry the new token. If keeping
  `attach-ext` for grep continuity is preferred, add the wave
  count as a field instead — pick one, document in the commit.
- File-header negotiation comment (~38–47): check for
  "attach-blocker" wording that needs the wave-blocker clause.

## Step 5 — quick gates

- `cargo test -p grus-eda-core --lib drt::maze` (unit tests —
  check for `UnroutedNet`/`blockers` literal constructors in the
  test module ~10693+; `test_maze_pin_collision`-adjacent unit
  tests may build `UnroutedNet` literals needing the new field —
  actually `blockers` is `Vec<WaveBlocker>` so literals like
  `vec![(0,3)]` become `vec![WaveBlocker{..}]` or use a helper).
- `cargo clippy --workspace --all-targets -- -D warnings`.
- `cargo test --workspace --profile verify` — non-ignored legs
  must pass; s4 literals will fail until Step 7 re-pins (run
  anyway to catch non-s4 regressions early; `test_unrouted_probe_gcd`
  default must stay green — BothParties byte-identical proof).

## Step 6 — re-measure all four postures (worktree, attended)

Same legs as Step 0, post-change, in the worktree, teed to
`runs/drt-neg-wave-blockers/`. Copy committed `.log` extracts
into `tests/designs/<d>/` before merge can fire.

- s4 legs (picorv32 ~20–35 min, gcd fast) — expect route_digest,
  DEF xxh3, unrouted totals, class counts, crosstab cells to
  move; `WB|` census lines to shift (fewer `neg_wave` pins, owner
  overlap rising as walls move).
- Default legs — route_digest/DEF xxh3/class/crosstab literals
  must NOT move (BothParties gate); the record-shape change is
  invisible to routes.
- Acceptance gate vs v0.18.9 baselines: picorv32 s4 unrouted
  **nets ≤ 1,091** (pins may churn, documented); `neg_wave` pins
  measured reduction vs 1,499; gcd s4 unrouted nets ≤ 28. If
  unrouted nets increase on either s4 posture, the union
  under/over-covered — stop and reconsider (model.md §5) before
  re-pinning.

## Step 7 — determinism + DRC/antenna

- Determinism: s4 legs' `route_digest`/DEF-xxh3 reproduce across
  Step-0 (main) and Step-6 (worktree) runs — two processes;
  `test_maze_determinism{,_picorv32}`,
  `test_unrouted_probe_deterministic_gcd` green (full
  `AttachCensus` equality — untouched, must hold).
- DRC: `grus-eda drc --tlef <…> --lef <…> --def <pre|post s4 DEF>
  --reference tests/designs/<d>/<d>.drc.reference.json --json
  <out>` on Step-0 pre DEFs (main checkout
  `runs/drt-neg-wave-blockers/<d>.s4.pre.def`) and Step-6 post
  DEFs (worktree `…/<d>.s4.post.def`), both designs; compare
  `findings_total` per rule + antenna counts vs the same-posture
  pre-change DEF (v0.18.9 committed baselines: re-derive from
  `<d>.drc.reference.json`, don't quote memory).

## Step 8 — prove-red (AGENTS §7.7)

Temporarily delete the wave-owner loop (the pre-change behavior —
do **not** a kind filter: kind-3 `Pin` owners are also `NetId`s
and would wrongly enter `ext`): run the **gcd s4** leg in the
worktree (cheap): `route_digest` must revert to the v0.18.9
`GCD_S4_ROUTE_DIGEST` literal — proving the union is what moves
the route. Restore, re-run green. Record both runs in
`docs/results.md`. (If the wave union happens not to move gcd s4
— possible if its new owners don't change outcomes — prove-red
on picorv32 s4 instead, or prove the *record* red: drop `owner`
capture and show the census lines lose attribution. Decide from
Step-6 evidence; name the choice in results.md.)

## Step 9 — docs + version + extracts

- `docs/results.md`: dated entry — mechanism (model.md §6
  numbers), record change, extension union, before/after tables
  (unrouted nets/pins, `neg_wave`/`neg_wave_obs_frontier`/
  `neg_wave_unattributed` pins, `offer-blk`/`WB|` census lines,
  route_digest/DEF xxh3, DRC/antenna), prove-red, what was/wasn't
  run.
- `docs/e6-drt.md`: §7 probe/root-cause description (~1051–1107)
  gains the `WaveBlocker` record + owner field; the
  `AttachCensus.blockers`/extension paragraph (~786–840) gains
  the wave-owner union source; the `blockers` census note
  (~1128–1141) updates the record shape.
- `docs/e6-negotiation.md`: rip-up/bad-set section — the
  extension's input set now includes wave-death owners; check
  for "attach-blocker" wording needing the generalization.
- `docs/status.md`: E6 row residual figures post-measurement;
  header "Last updated" line per convention.
- Committed `.log` extracts per convention:
  `tests/designs/gcd/gcd.drt.neg-wave-blockers.s4.log`,
  `tests/designs/gcd/gcd.drt.neg-wave-blockers.default.log`,
  `tests/designs/picorv32/picorv32.drt.neg-wave-blockers.s4.log`,
  `tests/designs/picorv32/picorv32.drt.neg-wave-blockers.default-steer.log`
  (trim to legs actually re-run; include the `WB|` census
  sections).
- `Cargo.toml` `[workspace.package] version` 0.18.9 → **0.18.10**
  (patch — quality fix on the negotiation path) in the Phase-B
  commit.
- Re-pin moved literals in the s4 probe legs (route_digest, DEF
  xxh3, unrouted nets/pins, class counts, crosstab cells,
  `WB|` aggregates) — copy printed values from green runs only,
  record old → new in commit message + results.md; update stale
  doc-comments citing v0.18.9 numbers (AGENTS §7.8).

## Ordering rationale

Baseline-first (main checkout, pre-change `dev`) for the same two
reasons as `drt-attach-blocker-scope`: outputs survive the merge
(kurena#39) and the DRC comparison needs pre-change DEFs. Phase A
lands before Phase B so the observational record is independently
verifiable (Step 3's "nothing moves" gate) — and so a Phase-B
surprise can be bisected against a known-good record. Post-change
legs run attended in the worktree because `approve = "on_pass"`
can merge — deleting the worktree — the moment verify+review
pass.
