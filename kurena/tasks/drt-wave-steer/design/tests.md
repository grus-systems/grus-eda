# tests — pins, fixtures, and verify triage

Three layers: maze.rs internal unit pins (the `attach_fx`/`fx_paint`
fixture family ~L7404–7602), tests/drt.rs integration pins, and the
golden/digest surface. While `wave_steer` ships `false`, every
existing pin must hold *bit-identically* — the mechanism is inert
by construction (`attach_offers = None` → `surcharge ≡ 0`).

## 1. Internal unit pins — `maze.rs` `#[cfg(test)] mod tests`

Fixture notes: `attach_fx` builds a `NetGraph`/`NetTopo`/`NetAdj`/
`Occupancy` with controllable attach nodes and foreign marks;
`fx_paint` drives `try_pin_paint` directly. `attach_offer` and the
`attach_w` build are new surfaces — pins go next to the existing
attach tests.

- `test_attach_offer_strict_free` — `v ∈ pin_nodes[pi].1` → `0`,
  regardless of other marks.
- `test_attach_offer_clean_zero` — no hits → `0` (res_hist off).
- `test_attach_offer_foreign_scored` — one foreign `Net` hit →
  `(OCC_PENALTY + hist·HIST_STEP)·1`; two distinct foreign nets →
  `·2`; own-net hits → still clean.
- `test_attach_offer_immovable_block` — `Obs` or foreign `ObsPin`
  hit → `ATTACH_BLOCK_PRICE`; foreign `Net`/`Pin` under `hard` or
  `Disabled` → also `ATTACH_BLOCK_PRICE` (the `prov_enabled` gate).
- `test_attach_offer_access_arm` — an `Access` arc landing at `v`
  prices via+stub hits identically to the `Proj` arm; arc with
  `av.b != v` does not contribute.
- `test_attach_offer_proj_arm` — layer mismatch / non-adjacent
  `(x != cx && y != cy)` / `seg_allowed` failure → candidate
  skipped, not scored; `topo.projected[pi] == false` → Proj arm
  never runs (Access still can).
- `test_attach_w_min_aggregation` — two member pins at one node
  with offers {clean=0, foreign=8} → `attach_w = 0`; connected pin
  filtered out; node with no unconnected attachable member → `0`
  after the `u32::MAX`→0 map.
- `test_extend_once_steer_prefers_clean_attach` — **the prove-it-
  red core**: toy graph where pin p's nearest attach node sits on
  a foreign-marked stub (offer > 0 / `ATTACH_BLOCK`) and a slightly
  farther attach node is clean. Assert the steered `extend_once`
  connects via the clean node (compare `used_edges`/parent chain
  or final `in_tree` set against the unsteered run). Development
  flip: pass `None` for `attach_offers` → the contested node must
  win → confirms the pin can fail.
- `test_extend_once_steer_off_identical` — same fixture, `None`
  offers → `dist`/parent/winner identical to pre-change behavior
  (implicitly covered by the divergence pin below, kept as the
  unit-level statement).

## 2. Integration pins — `tests/drt.rs`

- `test_wave_steer_disabled_inert` — `route_nets` with
  `MazeConfig { occ: OccMode::Disabled, wave_steer: true, .. }` on
  the gcd fixture inputs → `route_digest == GCD_OCC_OFF_DIGEST`.
  The §3 single-gate argument made executable: Disabled + steer
  must be byte-identical.
- `test_wave_steer_divergence` — steered vs unsteered gcd digests:
  the shipped `res_hist_step` is already `0`, so this is the
  default-config comparison. Assert they *differ* if Step-4
  measurement shows offer variance on gcd; if offers are uniform
  there (all clean / all blocked), assert equality with a comment
  naming why — decide from the census numbers, not hope. Either
  way the off-path pin is `digest(steer-off) ==
  GCD_ROUTE_DIGEST`.
- `test_wave_steer_determinism` — steered gcd route at threads 1
  vs 8 → identical `route_digest` (mirror
  `test_rayon_route_determinism`'s pattern; `attach_offers` is
  per-attempt local, `&`-shared inputs only).
- `test_net_graph_rebuild_identity` — unchanged, must hold
  (graph.rs untouched).
- `test_maze_occupancy` — unchanged; steer does not interact with
  the Enabled/Disabled census split.
- Probe call sites — pass `false` (route legs run unsteered);
  literals unchanged. If a steered measurement leg lands, its
  probe mirror passes `true` — see `measurement.md` §5.

Not pinned: `AttachStats::steer_paid`/`steer_blocked` values
(observational — asserted only as "present and finite" if at all);
`attach_offer` absolute scores beyond the unit fixtures (design-
specific, covered by divergence).

## 3. Goldens and digest files

- `wave_steer: false` (shipped default): **zero movement** —
  `GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`, gcd probe literals,
  `gcd.drt.ours.routed.def`, `gcd.drt.ours.reference.json`,
  picorv32 literals all stay. `generate_drt_ours.sh gcd` +
  `check_drt_ours.sh gcd` must produce empty `git diff` — the
  inertness proof by run.
- Steered legs (`--wave-steer` / `wave_steer: true` tests): output
  legitimately moves → goldens regenerate **only if posture flips
  default-on**, via the committed scripts, never hand-edited
  (E0 rule 1). The steered routed DEF is measurement evidence, not
  a shipped artifact, while opt-in.
- picorv32 placed DEF is gitignored — steered picorv32 legs need
  `generate_ref.sh` inputs first (precedent: prior tickets).

## 4. Verify-failure triage

- Any digest/literal movement with `wave_steer: false` → inertness
  bug: the `None` path must be bit-identical. Suspects: `attach_w`
  built unconditionally, `surcharge` not gated, `AttachStats`
  field affecting `route_digest` (it must not — observational
  only, never serialized), or the `mode == Enabled` conjunct
  misplaced.
- `GCD_OCC_OFF_DIGEST` red with steer on → the Disabled gate leaked
  (offers built under `Disabled`, or `prov_enabled` semantics
  diverged from `try_pin_paint`).
- Determinism red → `attach_offers` must stay inside `route_one_net`
  (per-attempt); a shared/mutable table or `&mut` inside `par_iter`
  breaks the contract.
- `test_extend_once_steer_prefers_clean_attach` red → check the
  fixture actually creates offer divergence (foreign mark on the
  near attach stub, clean far one) before touching mechanism code.
- Steered-route `iter_prov`/`prov_committed` anomalies → steer
  changes *which* corridor attaches; provisional-attach invariants
  (`prov_committed > 0` ⇒ `iter_prov` moves) still hold — a
  violation is a mechanism bug, not noise.
- Golden/script mismatch → rerun the exact committed script,
  `git diff`, find the cause; never hand-edit numbers.
