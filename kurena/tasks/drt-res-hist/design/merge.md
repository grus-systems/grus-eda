# merge — integrating dev (`drt-attach-probes`) into the branch

`dev` = `013c6cd` (v0.16.2 `drt-attach-probes` merged). Branch base =
`d74c342`. Merge with `git merge dev` on `kurena/drt-res-hist` — a
merge commit, not a rebase: the kurena commit chain and any pushed
branch state stay intact, and `kurena approve`'s branch→dev merge
becomes clean.

## Conflict inventory

Both sides touched since `d74c342`:

| file | ours | dev | resolution |
|---|---|---|---|
| `Cargo.toml` | `version = "0.17.0"` | `version = "0.16.2"` | **0.17.0** — subsumes; attach-probes is unreleased (latest tag v0.16.0) |
| `Cargo.lock` | res-hist deps | attach-probes deps | take ours, then `cargo check` regenerates |
| `crates/grus-eda/Cargo.toml` | `grus-eda-core = "0.17"` | unchanged (`"0.16"` on both bases — only ours moved) | ours (`"0.17"`) |
| `crates/grus-eda-core/src/drt/maze.rs` | ResHist stack + `res_hist` params | `EdgeProbe::Rect`, `stub_probe`, `attach_probes`, `edge_probe` refactor | union — rules below |
| `crates/grus-eda-core/tests/drt.rs` | res-hist pins/test/imports | attach-probes literals | union — rules below |
| `docs/results.md` | 2026-11-30 res-hist entry appended | 2026-11-29 attach-probes entry appended at the same position | both, chronological: attach-probes entry then res-hist entry |
| `docs/e6-drt.md` | §7 res-hist paragraph + cost-table row | attach-probes probe/collision text (~§6/§7 boundary) | union; different regions, likely clean or trivial |
| `docs/status.md` | "Last updated" line rewritten for v0.17.0 | rewritten for v0.16.2 | merged chain — res-hist line first, attach-probes line becomes its `Previous:` (it already carries the v0.16.1 chain) |
| `tests/designs/gcd/gcd.drt.ours.routed.def` | regenerated at step 4 | regenerated at attach-probes | **regenerate post-flip** (Step 4) — expected byte-identical to dev's; do not hand-merge DEF |
| `tests/designs/gcd/gcd.drt.ours.reference.json` | regenerated at step 4 | regenerated at attach-probes | **regenerate post-flip** via `check_drt_ours.sh` — embeds `grus_eda_version`/`route_ms`, never byte-stable |
| `tests/designs/picorv32/picorv32.drt.ours.reference.json` | unchanged (deferred) | regenerated | take dev's wholesale |

Dev-only (clean take): `kurena/tasks/drt-attach-probes/`,
`tests/designs/picorv32/*` routed.def stays untouched on both sides.
Ours-only (clean take): `crates/grus-eda-core/src/drt/probe.rs`,
`crates/grus-eda/src/main.rs` — dev did not touch them
(`git diff d74c342 dev` is empty for both).

## maze.rs — the semantic merge

Dev's attach-probes changes: `EdgeProbe::Rect { l, r }` variant;
`edge_probe` refactored to extract tree-edge/via probes;
`stub_probe` + `attach_probes` resolve attach paint after
`ClosureResult::Done`; `probe_collisions` gained the `Rect` arm
(`scan_rect` + `exempt_obs` then `record_hits`); `route_one_net`
emits the extended probe set. Ours: the whole `ResHist` stack —
`ResKey`/`ResHist`/`cells`/`span_rect`/`stub_committed_rect`/
`cells_sorted`/`rect_expand_s`/`fallback_line_keys`/`ResCtx`/
`CellPair(Cache)` types, the `edge_cost` res term + `res_hist`/`keys`
params, `record_hits`' `ResCtx` + demand block, `probe_collisions`'
`res`/`demand` params, `route_prepared`'s `res_hist`/`res_demand`/
`apply`, `MazeConfig.res_hist_step`, unit pins.

Resolution rules:

1. **Keep both feature sets.** Dev's probe-extraction structure and
   our ResHist plumbing are orthogonal — union, not either/or.
2. **`route_one_net` signature**: dev's body + our trailing
   `res_hist: &ResHist` param; every call site passes `&res_hist`
   (route legs) or `&ResHist::default()` (probe/tests).
3. **`probe_collisions` signature**: dev's probe loop + our
   `res: &ResHist, demand: &mut BTreeSet<ResKey>` params and
   `ResCtx` construction.
4. **`record_hits` signature**: ours wins — it is a superset
   (`rctx: &mut ResCtx` carries occ/hist/demand). Dev's collision
   recording logic inside the hit loop is unchanged.
5. **`own_rect` per arm — the required addition**: dev's `Rect` arm
   must compute the committing probe's committed rect and pass it to
   `record_hits` like the other arms:
   - `Wire`/`Stub` → `span_rect(axis, w2, line, c, d)` (existing);
   - `ViaFp` → placed pair-default rect per routing rect (existing);
   - **`Rect { l, r }` → `own_rect = r` on layer `l`** — the fill
   rect *is* the committed shape (`fills` commit `r` verbatim;
   `cells(occ, l, &r)` prices it directly, no endcap transform).
   Without this arm, fill collisions record `Collision`s but
   contribute no `ResKey` demand — spec §2.2's every-foreign-Hit
   rule broken for exactly the probe class attach-probes added
   (goal.md's "larger probe set").
6. **`hit_bbox`, `span_rect`, `exempt_obs`, `scan_*`**: verify the
   merged versions are dev's (attach-probes may have moved helpers);
   our demand code depends on `hit_bbox(h)` returning the foreign
   committed rect and `span_rect` being the ±`w/2` endcap rect.
7. **Unit tests**: keep dev's `test_stub_probe`/
   `test_attach_probes_*` and our `res_hist_*`/`test_edge_cost_*`
   pins; the `drt_search_inputs_are_sync_send` assert stays.

## tests/drt.rs — pin resolution

Set the pins to **dev's values** — they are the step-0 targets proven
in Step 4, not assumptions:

- `GCD_ROUTE_DIGEST = 0xb5e6912dae8f0634` (dev's const).
- `test_unrouted_probe_gcd` literals = dev's: 80 nets / 93 pins,
  `neg_attach_stub` 53, `neg_wave` 36, `geom_pocket` 4, with dev's
  comment (attach-probes moved one pin's death class).
- Keep ours: `GCD_OCC_OFF_DIGEST` const + assert, the
  `RES_HIST_STEP` import, `test_res_hist_step_divergence`, our
  res-hist comments merged with dev's literal comments.
- picorv32 literals: identical on both branches — no conflict;
  they stay.

If Step 4 proves any of these wrong, the failure is a real
inertness bug — investigate before touching a pin (Step 4's triage
rules apply unchanged).

## Post-merge smoke (before quantum/posture work)

- `cargo check --workspace` clean.
- `cargo test --profile verify -p grus-eda-core --lib` — maze.rs
  unit pins incl. both sides' new tests (verify profile reuses the
  artifacts Step 6 needs anyway).
- Do **not** run the `tests/drt.rs` route legs yet — the pins are
  step-0 targets but the default is still step 4 until Step 3;
  legs run in Step 4/6.
- `git diff dev -- crates/grus-eda-core/src/drt/maze.rs` review pass:
  confirm no res-hist block was dropped and no attach-probes block
  was lost — the two features interleave in `probe_collisions`/
  `record_hits`/`route_prepared`.
