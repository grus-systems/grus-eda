# drt-blocker-ext-w4-postb1 — Test & literal impact

Every `ATTACH_EXT_MAX_WINDOWS` consumer, audited on this
HEAD (v0.18.17 — post-B1: `extend_clean_miss` + `NW|`
census landed since the pre-B1 w4 audit). The constant's
only *behavioral* consumer is the fire gate; everything else
is docs, comments, or test predicates that encode the bound
arithmetically. The scratch `= 2` legs need **no** test-code
change — they are the same legs on a temporary constant.

## Behavioral consumers (`maze.rs`)

| site | role | action |
|---|---|---|
| ~60 `pub const ATTACH_EXT_MAX_WINDOWS: u32 = 3` | the bound | `3 → 4` (keep-4 branch only); `= 2` scratch legs are uncommitted |
| ~9427 `if ext_windows < ATTACH_EXT_MAX_WINDOWS && displacer` | fire gate | unchanged — reads the const |
| ~9464 `cap = cap.saturating_add(ATTACH_EXT_SOFT_ITERS + 1)` | per-fire grant | unchanged (+4 per fire, now ≤4 fires) |
| ~8618 `let mut ext_windows = 0u32` | counter | unchanged |
| ~9469–9499 `ExtFire` push + re-queue | per-fire record/trajectory | unchanged — N-ary `windows` Vec |
| ~46–60, ~131–135, ~1237, ~1253, ~1297, ~1351 doc comments | rationale/bounds | symbolic — verify wording, cite this ticket's measurement if kept |
| ~5011 `extend_clean_miss` / ~5959 call site | post-B1 mechanism | **untouched** — per-net post-wave pass, orthogonal to the window machinery; its presence is why the baseline literals differ from pre-B1 |
| `grus-eda/src/main.rs` ~1048 (`--max-iters` help text) | symbolic mention in help string | unchanged — names the constant, no literal bound |
| `grus-eda-core/src/drt.rs` ~24 (re-export) | import surface | unchanged |
| ~10075 `route_digest` (hashes `iterations` ~10146 + `iter_stats` ~10147) | identity | unchanged — a fired window-4 moves the digest even if geometry is identical; DEF `xxh3` remains the geometry check |

`BlockerExtReport.windows: Vec<ExtWindowReport>` is already
N-ary — **no record-schema change**; the `WE|` census prints
per-window lines in a loop, so a fourth fire needs no census
code change.

## `NW|` census semantics under `= 2` / `= 4` (new vs pre-B1)

`wave_neg_census` (`tests/drt.rs` ~3743) mirrors the router's
ext computation **at the final rip-up iteration** (~3796–3825):

- under `= 3` (`iterations=20`): the `w4_*` fields are the
  would-be **window-4** input — postb1's committed reading
  (`w4 owners` 1,030 picorv32 / 7 gcd);
- under `= 2` (`iterations=16`): the would-be **window-3**
  input;
- under `= 4` (`iterations=24`): the would-be **window-5**
  input.

The fields stay named `w4_*` (observational; renaming would
churn every pin for zero routing value) but their doc
comment (~3796–3799, "under `= 3` … exactly the input `= 4`
would see") is reworded value-agnostically in the `= 4`
commit if keep-4 ships (the revert branch restores the
original wording — strict byte-identity). All `NW|`
literals re-pin from green runs in the keep-4 branch; the
`= 2` leg's `NW|` output is scratch evidence only. The same
shift applies to `att_in_win`/`att_died_win` — `last_win`
(~3831) becomes window 4 under `= 4`, so "in last window's
granted iters" re-bases to iters 21–24 (`post_win`/`died_post`
stay 0 by construction — the last granted iter is still the
final hard iter).

## Test predicates that encode the bound

### `maze.rs` `test_displacer_ripup_bad_set` (~15239)

- `iter_stats.len() == max_iters + ATTACH_EXT_MAX_WINDOWS ·
  (SOFT_ITERS + 1)` — symbolic, auto-scales to `3 + 16 = 19`.
  **Verify the fixture really fires 4 windows**: each hard
  iteration re-derives `ext = {net0}` (net1 keeps failing,
  names committed net0 as its wave-death kind-2 owner), so
  all `MAX_WINDOWS` fires are expected at iters 3, 7, 11, 15
  (`max_iters = 3`, grant = 4) — but if the fixture stops
  re-arming earlier the assert fails and the fixture (not
  the assert) needs strengthening. (`extend_clean_miss` is
  orthogonal to the window count — it runs identically
  under `= 3`/`= 4`; the v0.18.17 suite is green, so only
  the 4th-fire count is in question.)
- The `attempted`-non-increasing `.all()` predicate
  (~15344–15360) was generalized by w3 to cover every grant
  boundary `(it − base) % grant == 0 && (it − base)/grant <
  ATTACH_EXT_MAX_WINDOWS` — auto-covers iters 3/7/11/15 under
  `= 4`. **No edit expected**; confirm by reading.

### `tests/drt.rs` `test_displacer_ripup_divergence` (~6142)

Same shape on the real gcd `Displacer`+default-step route:
w3-generalized predicate auto-covers the iter-20 boundary
(`max_iters = 8` → iters 8/12/16/20). The `disp` digest is
*not* literal-pinned (only `!= both` + clean end state
`prov_collisions == 0`, `collisions`/`pin_collisions`
empty), so a fourth fire there moves nothing pinned — but
the boundary assert would go red without the (already-
landed) generalization. If window 4 fires on this route,
`iter_stats` grows by 4 — the predicate still holds; watch
the clean-end-state asserts.

### Literal-pinned routes that could see a fourth fire

| test | posture | literal | risk |
|---|---|---|---|
| `test_unrouted_probe_gcd_s4` (~5217) | s4 displacer | `GCD_S4_ROUTE_DIGEST`/`_DEF_XXH3` (~2502–2503) + ~80 census asserts (~5281–5474: `WB|`/`WE|`/`WD|`/`NW|`/crosstab/class counts) | re-pin **iff** `WE| windows=4` (keep-4 branch) |
| `test_unrouted_probe_picorv32_s4` (~5488) | s4 displacer | `PICORV32_S4_*` (~2504–2505) + ~90 census asserts (~5556–5768) | same |
| `test_displacer_ripup_occ_disabled` (~6222) | `OccMode::Disabled` + `Displacer`, gcd default cfg | `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` (~2493, asserted ~6237) | **audit**: the attach side cannot fire under `Disabled` (`attach_offer` needs `Enabled`), but wave-death kind-2 owners in `u.blockers` are claimed posture-independent — check `route.blocker_ext.windows.len()` on this route under `= 4`. If a fourth fire moves the digest it is a legitimate opt-in-posture change → re-pin + disclose (not the shipped default). **Non-ignored** — the verify suite is the tripwire |
| `test_displacer_rayon_determinism` (~6519) | gcd `Displacer` | none (t1==t8 equality only) | safe — any fire is identical across thread counts |
| `test_ripup_res_hist_only_resolution` (maze.rs ~15400) | toy corridor, `ResHistOnly`/`Displacer` step 4 | rh4==dp digest equality + `iter_stats[1].attempted==1` | safe — both arms fire identically; iter-2 assert precedes any window |
| `test_res_hist_step_divergence` (~5807) | gcd default `BothParties` | `GCD_ROUTE_DIGEST` etc. | unreachable — `displacer` false |
| `test_unrouted_probe_gcd` (~4779, **non-ignored**) / `_gcd_steer` ~4862 / `_picorv32` ~5063 / `_picorv32_steer` ~5182 | shipped defaults | `GCD_ROUTE_DIGEST`, class literals, `blocker_ext.is_none()` asserts | unreachable — `BothParties` gate; **this is the byte-identity evidence** |
| emit/self-DRC/determinism tests | default postures | various | unreachable |

`route_digest` hashes `iterations` + `iter_stats`
(`maze.rs` ~10146–10152): a fired window-4 changes the
digest even if final geometry is identical — expected, not
a bug. DEF `xxh3` remains the geometry-level identity check.

## Non-ignored suite coverage

`cargo test --workspace --profile verify` runs every
non-ignored test — including `test_unrouted_probe_gcd`,
`test_displacer_ripup_*`, `test_maze_determinism*`, and the
maze unit tests. **The s4 probe legs and the picorv32
default legs are `#[ignore]`d** — their literals are
exercised only by the measurement legs (Step 3), which are
the intended tripwire: a fourth fire fails them by design
and the numbers get re-pinned (keep-4) or reverted. A fourth
fire on any *non-ignored* displacer posture
(`test_displacer_ripup_occ_disabled`,
`test_displacer_ripup_divergence`, the maze fixture tests)
surfaces in the verify suite as a literal/assert failure —
investigate each hit rather than blanket re-pinning.

## Prove-red targets

- keep-4: `= 3` must revert gcd s4 to
  `0x85ac2f39ccdef8b8` / 10 unrouted / `WE| windows=3`
  (iters 8, 12, 16) — the v0.18.17 route exactly.
- The generalized boundary predicates must still *fail* if a
  rise occurs at a non-boundary position — they cover every
  window grant boundary up to `ATTACH_EXT_MAX_WINDOWS`, they
  do not remove the check.
- The `= 2` legs themselves are a standing prove that the
  window machinery (not `extend_clean_miss` or the census)
  owns the `= 3`↔`= 4` divergence: windows 1–2 bit-identical
  across all three states, divergence exactly at the
  window-3-end hard iter.
