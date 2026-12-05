# drt-blocker-ext-w4 — Test & literal impact

Every `ATTACH_EXT_MAX_WINDOWS` consumer, audited on this HEAD
(v0.18.12 — the w3 generalization already landed). The
constant's only *behavioral* consumer is the fire gate;
everything else is docs, comments, or test predicates that
encode the bound arithmetically.

## Behavioral consumers (`maze.rs`)

| site | role | action |
|---|---|---|
| ~60 `pub const ATTACH_EXT_MAX_WINDOWS: u32 = 3` | the bound | `3 → 4` (keep-4 branch only) |
| ~8515 `if ext_windows < ATTACH_EXT_MAX_WINDOWS && displacer` | fire gate | unchanged — reads the const |
| ~8552 `cap = cap.saturating_add(ATTACH_EXT_SOFT_ITERS + 1)` | per-fire grant | unchanged (+4 per fire, now ≤4 fires) |
| ~7745 `let mut ext_windows = 0u32` | counter | unchanged |
| ~46–60 `ATTACH_EXT_SOFT_ITERS`/`ATTACH_EXT_MAX_WINDOWS` docs | rationale | generic/symbolic — verify wording, cite this ticket's measurement if kept |
| ~131–135 `MazeConfig::max_iters` doc (`MAX_WINDOWS · (SOFT_ITERS+1)` bound) | symbolic | correct as written (=24 max iters under `= 4`) |
| ~963–972, ~988, ~1032, ~1085–1093 `BlockerExtReport`/`RouteDb` docs | symbolic | correct — `windows` Vec is N-ary, no schema change |
| ~7741–7744 comment ("capped at `ATTACH_EXT_MAX_WINDOWS`") | generic | unchanged |

`BlockerExtReport.windows: Vec<ExtWindowReport>` (~973) is
already N-ary — **no record-schema change**; the `WE|` census
(`tests/drt.rs` ~3227–3268) prints per-window lines in a
loop, so a fourth fire needs no census code change.

## Test predicates that encode the bound

### `maze.rs` `test_displacer_ripup_bad_set` (~14424–14448)

- `iter_stats.len() == max_iters + ATTACH_EXT_MAX_WINDOWS ·
  (SOFT_ITERS + 1)` — symbolic, auto-scales to `3 + 16 = 19`.
  **Verify the fixture really fires 4 windows**: each hard
  iteration re-derives `ext = {net0}` (net1 keeps failing,
  names committed net0 as its wave-death kind-2 owner), so
  all `MAX_WINDOWS` fires are expected at iters 3, 7, 11, 15
  (`max_iters = 3`, grant = 4) — but if the fixture stops
  re-arming earlier the assert fails and the fixture (not
  the assert) needs strengthening.
- The `attempted`-non-increasing `.all()` predicate
  (~14426–14440) was generalized by w3 to cover every grant
  boundary `(it − base) % grant == 0 && (it − base)/grant <
  ATTACH_EXT_MAX_WINDOWS` — auto-covers iters 3/7/11/15 under
  `= 4`. **No edit expected**; confirm by reading, not by
  assuming.

### `tests/drt.rs` `test_displacer_ripup_divergence` (~4496–4508)

Same shape on the real gcd `Displacer`+step-0 route:
w3-generalized predicate auto-covers the iter-20 boundary
(`max_iters = 8` → iters 8/12/16/20). The `disp` digest is
*not* literal-pinned (only `!= both` + clean end state), so
a fourth fire there moves nothing pinned — but the boundary
assert would go red without the (already-landed)
generalization, which is why it exists.

### Literal-pinned routes that could see a fourth fire

| test | posture | literal | risk |
|---|---|---|---|
| `test_unrouted_probe_gcd_s4` (~3710) | s4 displacer | `GCD_S4_ROUTE_DIGEST`/`_DEF_XXH3` (~2499–2500) + all census asserts (~3741–3883) | re-pin **iff** `WE| windows=4` (keep-4 branch) |
| `test_unrouted_probe_picorv32_s4` (~3897) | s4 displacer | `PICORV32_S4_*` (~2501–2502) + census asserts (~3932–4085) | same |
| `test_displacer_ripup_occ_disabled` (~4539) | `OccMode::Disabled` + `Displacer`, step 0 | `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` (~2490, asserted ~4105/~4185/~4556) | **audit**: the attach side cannot fire under `Disabled` (`attach_offer` needs `Enabled`), but wave-death kind-2 owners in `u.blockers` are claimed posture-independent — check `leg.route.blocker_ext.windows.len()` on this route. If a fourth fire moves the digest it is a legitimate opt-in-posture change → re-pin + disclose (not the shipped default). The =2→=3 transition did not move it (no third fire recorded) |
| `test_displacer_rayon_determinism` (~4830) | gcd `Displacer` | none (t1==t8 equality only) | safe — any fire is identical across thread counts |
| `test_ripup_res_hist_only_resolution` (maze.rs ~14467) | toy corridor, `ResHistOnly`/`Displacer` step 4 | rh4==dp digest equality + `iter_stats[1].attempted==1` | safe — both arms fire identically; iter-2 assert precedes any window |
| `test_res_hist_step_divergence` (~4124) | gcd default `BothParties` | `GCD_ROUTE_DIGEST` etc. | unreachable — `displacer` false |
| `test_unrouted_probe_gcd` / `_picorv32`(+`_steer`) | shipped default | `GCD_ROUTE_DIGEST`, class literals, `blocker_ext.is_none()` asserts | unreachable — `BothParties` gate; **this is the byte-identity evidence** |
| emit/self-DRC/determinism tests | default postures | various | unreachable |

`route_digest` hashes `iterations` + `iter_stats`
(`maze.rs` ~9234–9240): a fired window-4 changes the digest
even if final geometry is identical — expected, not a bug.
DEF `xxh3` remains the geometry-level identity check.

## Non-ignored suite coverage

`cargo test --workspace --profile verify` runs every
non-ignored test — including `test_unrouted_probe_gcd`,
`test_displacer_ripup_*`, `test_maze_determinism*`, and the
maze unit tests. **The two s4 probe legs are `#[ignore]`d** —
their literals are exercised only by the measurement legs
(Step 2), which are the intended tripwire: a fourth fire
fails them by design and the numbers get re-pinned (keep-4)
or reverted. A fourth fire on any *non-ignored* displacer
posture surfaces in the verify suite as a literal/assert
failure — investigate each hit rather than blanket
re-pinning.

## Prove-red targets

- keep-4: `= 3` must revert gcd s4 to
  `0xb3eefae28e7839d1` / 12 unrouted / `WE| windows=3`
  (iters 8, 12, 16).
- The generalized boundary predicates must still *fail* if a
  rise occurs at a non-boundary position — they cover every
  window grant boundary up to `ATTACH_EXT_MAX_WINDOWS`, they
  do not remove the check.
