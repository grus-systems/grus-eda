# drt-blocker-ext-w3 — Test & literal impact

Every `ATTACH_EXT_MAX_WINDOWS` consumer, audited on this HEAD.
The constant's only *behavioral* consumer is the fire gate;
everything else is docs, comments, or test predicates that
encode the bound arithmetically.

## Behavioral consumers (`maze.rs`)

| site | role | action |
|---|---|---|
| ~59 `pub const ATTACH_EXT_MAX_WINDOWS: u32 = 2` | the bound | `2 → 3` (keep-3 branch only) |
| ~8514 `if ext_windows < ATTACH_EXT_MAX_WINDOWS && displacer` | fire gate | unchanged — reads the const |
| ~8551 `cap = cap.saturating_add(ATTACH_EXT_SOFT_ITERS + 1)` | per-fire grant | unchanged (+4 per fire, now ≤3 fires) |
| ~7744 `let mut ext_windows = 0u32` | counter | unchanged |
| ~7741–7743 comment ("a second window keeps negotiating") | stale after bump | update to name the measured third-window outcome |
| ~46–49 `ATTACH_EXT_SOFT_ITERS` doc ("at most `ATTACH_EXT_MAX_WINDOWS` windows … a second window keeps negotiating") | rationale | update if kept at 3 — cite this ticket's measurement |
| ~131, ~971, ~1031, ~1085 docs (`MAX_WINDOWS · (SOFT_ITERS+1)` bound) | symbolic | correct as written; verify wording still true (=20 max iters) |

`BlockerExtReport.windows: Vec<ExtWindowReport>` (~969) is
already N-ary — **no record-schema change**; the `WE|` census
(`tests/drt.rs` ~3227–3268) prints per-window lines in a
loop, so a third fire needs no census code change.

## Test predicates that encode the bound

### `maze.rs` `test_displacer_ripup_bad_set` (~14423–14444)

- `iter_stats.len() == max_iters + ATTACH_EXT_MAX_WINDOWS ·
  (SOFT_ITERS + 1)` — symbolic, auto-scales to `3 + 12 = 15`.
  **Verify the fixture really fires 3 windows**: each hard
  iteration re-derives `ext = {net0}` (net1 keeps failing,
  names committed net0 as its wave-death kind-2 owner), so
  all `MAX_WINDOWS` fires are expected — but if the fixture
  stops re-arming earlier the assert fails and the fixture
  (not the assert) needs strengthening.
- The `attempted`-non-increasing `.all()` predicate
  (~14423–14436) hardcodes grant-boundary exceptions
  `k+1 == max_iters` and `k+1 == max_iters + SOFT_ITERS + 1`
  — with `max_iters = 3` that's iters 3 and 7. A third
  window's boundary sits at iter 11 (`max_iters +
  2·(SOFT_ITERS+1)`). **Generalize** the predicate to cover
  every grant boundary up to `ATTACH_EXT_MAX_WINDOWS` (e.g.
  `(k + 1 ≥ max_iters) && (k + 1 − max_iters) %
  (SOFT_ITERS + 1) == 0 && k + 1 ≤ max_iters +
  MAX_WINDOWS·(SOFT_ITERS+1)`), and update the comment
  naming windows 1–2.

### `tests/drt.rs` `test_displacer_ripup_divergence` (~4492–4504)

Same shape on the real gcd `Displacer`+step-0 route:
exceptions hardcode `max_iters` (=8) and
`max_iters + SOFT_ITERS + 1` (=12). **Generalize identically**
— needed only if a third window actually fires on that
posture (unknown until run; the generalized predicate is
correct either way). The `disp` digest is *not*
literal-pinned (only `!= both` + clean end state), so a
third fire there moves nothing pinned — but the boundary
assert would go red without the fix.

### Literal-pinned routes that could see a third fire

| test | posture | literal | risk |
|---|---|---|---|
| `test_unrouted_probe_gcd_s4` (~3710) | s4 displacer | `GCD_S4_ROUTE_DIGEST`/`_DEF_XXH3` + all census asserts | re-pin **iff** `WE| windows=3` (keep-3 branch) |
| `test_unrouted_probe_picorv32_s4` (~3893) | s4 displacer | `PICORV32_S4_*` + census asserts | same |
| `test_displacer_ripup_occ_disabled` (~4533) | `OccMode::Disabled` + `Displacer`, step 0 | `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` | **audit**: does the wave-death owner union fire under `Disabled`? The attach side can't (`attach_offer` needs `Enabled`), but `u.blockers` kind-2 owners are posture-independent — check `leg.route.blocker_ext` on this route. If a third fire moves the digest it is a legitimate opt-in-posture change → re-pin + disclose (not the shipped default) |
| `test_displacer_rayon_determinism` (~4824) | gcd `Displacer` | none (t1==t8 equality only) | safe — any fire is identical across thread counts |
| `test_ripup_res_hist_only_resolution` (maze.rs ~14463) | toy corridor, `ResHistOnly`/`Displacer` step 4 | rh4==dp digest equality + `iter_stats[1].attempted==1` | safe — both arms fire identically; iter-2 assert precedes any window |
| `test_res_hist_step_divergence` (~4120) | gcd default `BothParties` | `GCD_ROUTE_DIGEST` etc. | unreachable — `displacer` false |
| `test_unrouted_probe_gcd` / `_picorv32`(+`_steer`) | shipped default | `GCD_ROUTE_DIGEST`, class literals, `blocker_ext.is_none()` asserts | unreachable — `BothParties` gate; **this is the byte-identity evidence** |
| emit/self-DRC/determinism tests | default postures | various | unreachable |

`route_digest` hashes `iterations` + `iter_stats`
(`maze.rs` ~9233–9239): a fired window-3 changes the digest
even if final geometry is identical — expected, not a bug.
DEF `xxh3` remains the geometry-level identity check.

## Non-ignored suite coverage

`cargo test --workspace --profile verify` runs every
non-ignored test — including `test_unrouted_probe_gcd`,
`test_displacer_ripup_*`, `test_maze_determinism*`, and the
maze unit tests. A third fire on any non-ignored displacer
posture surfaces there as a literal/assert failure — that is
the intended tripwire; investigate each hit rather than
blanket re-pinning (only the two s4 legs are expected to
move, and only under keep-3).

## Prove-red targets

- keep-3: `= 2` must revert gcd s4 to
  `0xbf6fb55ad20e38f6` / 17 unrouted / `WE| windows=2`.
- The generalized boundary predicates must still *fail* if a
  rise occurs at a non-boundary position — they widen the
  exception set, they do not remove the check.
