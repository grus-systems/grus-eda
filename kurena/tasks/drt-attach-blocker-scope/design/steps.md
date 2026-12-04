# drt-attach-blocker-scope — Steps

Ordering: **baseline capture first** — this HEAD is pre-change and
`dev` in the main checkout is the same commit, so the s4 legs run
there (kurena#39: detached legs belong in the main checkout's
`runs/` dirs, which survive merges; the worktree's `runs/` is only
a `worktree_seed` copy that dies with the worktree). Baseline legs
reproduce the pinned v0.18.8 literals and emit the DEFs the DRC
comparison needs. Then the code change in the worktree, then
re-measure.

Post-change legs can only run where the change exists — the
worktree, pre-merge (`approve = "on_pass"` merges automatically
after verify+review, deleting the worktree). Run them **attended**,
never detached: a leg still in flight at merge is orphaned
(kurena#39 — ~52 h CPU lost twice before). All leg output is teed
to scratch under `tests/designs/<d>/runs/drt-attach-blocker-scope/`
(gitignored); committed `.log` extracts are copied in before the
run can merge. Test binaries resolve designs via
`CARGO_MANIFEST_DIR/../../tests/designs` — in the worktree that is
the seeded copy, which is correct (same inputs).

## Step 0 — baseline capture (pre-change, main checkout `dev`)

`dev` in the main checkout is the same commit as this worktree's
HEAD (pre-change), so the legs run there — outputs persist across
the merge (kurena#39). Run the measurement legs **before** touching
code; save DEFs and crosstab output under
`tests/designs/<d>/runs/drt-attach-blocker-scope/` (gitignored
scratch in the main checkout):

- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
  (~20–35 min route + probe; emits DEF via `emit_leg`, pins
  `PICORV32_S4_ROUTE_DIGEST`/`PICORV32_S4_DEF_XXH3`)
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
- `cargo test --release -p grus-eda-core --test drt
  test_unrouted_probe_picorv32 -- --ignored --nocapture`
  (steered-default; pins `PICORV32_*` default literals)
- `test_unrouted_probe_gcd` is **not** ignored — it runs in the
  normal suite; run it explicitly for the baseline log anyway.

Copy each leg's emitted DEF (`tmp_def` path printed by the leg, or
re-emit via the leg's `emit_leg`) to
`tests/designs/<d>/runs/drt-attach-blocker-scope/<d>.s4.pre.def` /
`<d>.default.pre.def`, and tee stdout to
`<d>.drt.attach-blocker-scope.{s4,default}.pre.log` scratch files.
Record the `offer-blk blk_net=`/`blk_pin=` crosstab lines — they
are the before/after blocker-count evidence.

If a baseline leg fails to reproduce the pinned v0.18.8 literals,
stop — the worktree HEAD drifted and the ticket's baselines are
invalid.

## Step 1 — per-node blocker sets in `attach_offers` (~4574)

- Change the tuple's second element to
  `Vec<Vec<AttachBlockers>>` — per-(pin, node), parallel to
  `offers[pi]`/`topo.attach[pi]`.
- Build loop: inside the `ids.iter().enumerate()` map, create one
  `AttachBlockers` per node (`let mut b = ...` inside the node
  closure, or index-assign into a pre-sized row vec), pass `&mut b`
  to `attach_offer`, collect the row alongside `row`.
- `attach_offer` signature **unchanged** — `blk: &mut
  AttachBlockers` now receives one node's owners. Update its doc
  (~5382–5393): "the pin's foreign owners" → "this offer node's
  foreign owners; the census fold unions the kept nodes' sets".
- `AttachBlockers` doc (~5356): "one pin's offer evaluation" →
  "one offer node's evaluation".
- `extend_once` call site (~4637) unchanged — it destructures
  `(offers, _)`.

## Step 2 — fold-site union (~4869–4900)

Inside `if let Some((offers, blk)) = &attach_offers`, per pin:

- Build the kept union: iterate `k` over `ids`, keep
  `blk[pi][k].net`/`.pin` where `run.in_tree[v]` (already computed
  in the class-count loop — reuse the same `k`/`v` iteration) and
  `offers[pi][k].cls != OFFER_CLEAN`.
- `t.blk_net = kept_net.len()`, `t.blk_pin = kept_pin.len()`,
  `t.blk_nets = kept_net` (clone or `mem::take` from a scratch —
  the tally owns the set).
- A pin with no kept nodes gets empty sets — `blk_net = 0`,
  `blk_nets` empty; `census.blockers` still gets the (empty) entry
  via the existing `fold_attach_census` insert, which the
  extension's `get(pin)` + `ext.extend(empty)` tolerates.

## Step 3 — estimate + doc comments

- `attach_offers_bytes` (~3938): the tuple's second vec is now
  `Vec<Vec<AttachBlockers>>` — per pin add a
  `size_of::<Vec<AttachBlockers>>()` row header plus
  `ids.len() * size_of::<AttachBlockers>()` for the node sets, and
  scale the set-content proxy (`2 * btree_est(ids.len(), u32)`)
  per node as well — the straightforward per-node formula is an
  acknowledged O(n²) worst case on the `~` proxy; keep the comment
  honest and revisit only if the `drt: mem` census column inflates
  visibly on the s4 legs.
- `AttachCensus.blockers` doc (~399–404): note the sets are scoped
  to in-tree `OFFER_FOREIGN` nodes (`drt-attach-blocker-scope`).
- `AttachPinRecord.blk_net`/`blk_pin` docs (~439–444): same scoping
  note.
- Extension comment (~8187–8202): one line noting the blocker sets
  are already narrowed to wall-capable owners.
- File-header negotiation comment (~38–47 / ~120 if it describes
  the extension's input) — check and amend if it claims
  "all foreign owners".

## Step 4 — unit-test helper (~12074–12111)

`steer_offers` builds `attach_offer` rows with one `blk` per pin;
mirror production by allocating `blk` per node (parallel vec) —
the tests only exercise prices/cls, so this is mechanical. The
`attach_fx` callers (~11803–11973) pass a throwaway
`AttachBlockers::default()` — unchanged.

## Step 5 — quick gates

- `cargo test -p grus-eda-core --lib drt::maze` (unit tests incl.
  `steer_offers`-based wave tests)
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --profile verify` before the long legs —
  ignored legs never run in it, so stale s4 literals don't matter
  here; what must pass **unchanged** is every non-ignored leg,
  above all `test_unrouted_probe_gcd` (default/BothParties posture —
  its pinned literals are the non-regression guard)

## Step 6 — re-measure all four postures (worktree, attended)

Same leg commands as Step 0, post-change, run **in the worktree**
(the only checkout carrying the change pre-merge) — attended, with
output teed to the worktree's
`tests/designs/<d>/runs/drt-attach-blocker-scope/` scratch. Copy
the committed `.log` extracts into `tests/designs/<d>/` **before**
the run can auto-approve (`approve = "on_pass"`): a leg still
running at merge is orphaned with the worktree (kurena#39). If a
leg cannot fit the window, defer it to a post-merge re-run on
`dev` in the main checkout and say so in `docs/results.md`.

- s4 legs (picorv32 ~20–35 min, gcd fast) — expect route_digest,
  DEF xxh3, unrouted totals, class counts, crosstab cells/skips to
  move; `offer-blk blk_net=`/`blk_pin=` lines to **shrink**.
- Default legs — route_digest/DEF xxh3/class/crosstab literals must
  NOT move; `offer-blk` lines shrink (observational only).
- Acceptance check vs v0.18.8 post-fix baselines: picorv32 s4
  unrouted ≤ 1,094 nets / ≤ 2,732 pins; gcd s4 ≤ 30 nets. If
  unrouted increases on either s4 posture, the narrowing
  under-covered — stop and reconsider the criterion (model.md §4)
  before re-pinning.

## Step 7 — determinism + DRC/antenna

- Determinism: the s4 legs' own `route_digest`/DEF-xxh3 pins
  reproduce across the Step-0 and Step-6 runs (two processes);
  `test_maze_determinism{,_picorv32}` and
  `test_unrouted_probe_deterministic_gcd` stay green (the latter
  also compares full `AttachCensus` equality across thread counts
  — narrowed sets must be deterministic).
- DRC: `grus-eda drc --tlef <…> --lef <…> --def <pre|post s4 DEF>
  --reference tests/designs/<d>/<d>.drc.reference.json --json
  <out>` on the Step-0 pre DEFs (main checkout
  `runs/drt-attach-blocker-scope/<d>.s4.pre.def`) and the Step-6
  post DEFs (worktree `runs/drt-attach-blocker-scope/<d>.s4.post.def`)
  for both designs; compare `findings_total` per rule and antenna
  net/pin counts pre vs post (v0.18.8 committed baselines: gcd s4
  0 findings / 0 antenna; picorv32 s4 `met1.2` pinned residual +
  antenna counts — re-derive from the committed
  `<d>.drc.reference.json`, don't quote memory).

## Step 8 — prove-red (AGENTS §7.7)

Temporarily widen the fold back to "all nodes' owners" (drop the
`in_tree`/`cls` conjuncts — the per-node union over every `k`
reproduces v0.18.8's `blk[pi]` exactly, `BTreeSet` union being
order-free), run the **gcd s4** leg in the worktree (cheap): the
route_digest must revert to `GCD_S4_ROUTE_DIGEST`
(`0xb6216427a729cd1a`) — proving the scoping is what moves the
route, not incidental churn. Restore, re-run to green. Record both
runs in `docs/results.md`.

## Step 9 — docs + version + extracts

- `docs/results.md`: dated entry — mechanism, criterion, before/after
  tables (unrouted nets/pins, `neg_attach_stub` pins, `offer-blk`
  blk_net/blk_pin sums, route_digest/DEF xxh3, DRC/antenna), the
  prove-red result, what was and wasn't run.
- `docs/e6-drt.md`: amend the `AttachBlockers`/offer-table
  paragraph (~786–829 area) and the `blockers` census note (~1123)
  for the scoping.
- `docs/status.md`: E6 row residual update post-measurement.
- Committed `.log` extracts per convention:
  `tests/designs/gcd/gcd.drt.attach-blocker-scope.s4.log`,
  `tests/designs/gcd/gcd.drt.attach-blocker-scope.default.log`,
  `tests/designs/picorv32/picorv32.drt.attach-blocker-scope.s4.log`,
  `tests/designs/picorv32/picorv32.drt.attach-blocker-scope.default-steer.log`
  (names per the `drt-neg-attach-stub` precedent; trim to the legs
  actually re-run).
- `Cargo.toml` `[workspace.package] version` 0.18.8 → **0.18.9**
  (patch — bug-fix-class narrowing) in the same commit as the code.

## Ordering rationale

Baseline-first for two reasons: `dev` is already pre-change so the
baseline legs run safely in the main checkout (kurena#39 — outputs
survive the merge), and the DRC comparison needs pre-change DEFs
that would otherwise require a stash/rebuild cycle. Post-change
legs run attended in the worktree because `approve = "on_pass"`
can merge — and delete the worktree — the moment verify+review
pass, so no leg may still be in flight then. The criterion is
fixed by the spec + model.md §4; the only decision left to
measurement is whether the narrowed set under-covers (Step 6
gate).
