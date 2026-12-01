# tests — pins for the displacer bad-set

> **Status: landed** at checkpoint `5c65084` — all pins below exist
> and pass (`--profile verify` spot-run at planning time). Kept as
> the design of record.

Three layers: a `route_prepared`-seam unit pin proving the
bad-set membership rule directly, integration divergence pins on the
gcd leg, and the CLI parse assert. All pins must be able to fail —
each asserts a property that the both-parties construction violates
or that the displacer construction uniquely produces.

## 1. Unit pin — `route_prepared` seam (maze.rs `#[cfg(test)]`)

`route_prepared` is the seam the spec names (`goal.md` Files): it
takes caller-prepared `topos` and a pre-premarked `occ`, so a
synthetic fixture can force a deterministic two-net collision
without a full LEF/DEF load.

Fixture sketch (final shape decided at implementation; the property
is what matters):

- Two guided nets whose guides force the same single-track corridor
  on one layer, so both snapshot-searches pick the identical path
  and the second committer's `probe_collisions` records a `prov`
  hit against the first committer's marks.
- `MazeConfig { ripup, .. }` run twice: `BothParties` and
  `Displacer`, `threads: 1`, small `max_iters` (≥3 so the soft
  iteration that records the collision is followed by a hard one).

Assertions (prove-it-red properties):

1. `iter_stats[0].prov_collisions > 0` in **both** runs — the
   fixture really produced a provisional collision (else the pin
   proves nothing).
2. `iter_stats[1].attempted` differs: `Displacer` attempts **one**
   net (the second committer only), `BothParties` attempts **two**
   (both parties of the `prov` collision). This is the direct
   bad-set membership proof — under `BothParties` the first
   committer is wrongly re-queued.
3. The kept party's route survives: in the `Displacer` run the
   first committer's `NetRoute` is present in `r.nets` after the
   rip-up (its marks were never cleared); in `BothParties` it is
   re-searched. Assert via `r.nets` membership / `unrouted` names,
   not digest.
4. `r.collisions.is_empty()` at end state in both — the mechanism
   must still converge to a clean `occ`.

This pin fails if: the bad-set branch is dropped (attempted = 2 in
both), if `displacers` collects the wrong party (attempted = 2 in
Displacer, or the kept net is the one re-queued), or if
`probe_collisions`' return is wired to the foreign side.

## 2. `record_hits` / `probe_collisions` return-value pins (maze.rs unit)

Small direct pins next to the existing `record_hits` tests
(~L8759–8854):

- `record_hits` returns `false` on a hits slice with only `Obs`/
  own-net occupants; `true` on a foreign `Net` hit; `true` on a
  foreign `Pin` hit (the `prov_pins` path — `saw` must be set
  before the `Net`/`_` split).
- `probe_collisions` returns `true` iff any probe arm recorded a
  hit — cover at least `Wire` and `Rect`; the `ViaFp`/`Stub` arms
  share the same `hit |=` accumulation and need no separate fixture
  if the OR is written once per arm.
- A duplicate-hit case: two identical foreign hits in one scan →
  still `true` (the `bool` reports *hits seen*, not deduped-set
  growth — the reason the design chose a return value over a
  `prov.len()` delta).

These fail if `saw` is set only on `Net` (Pin arm red) or only when
the `BTreeSet` grows (duplicate case red).

## 3. Integration pins — `tests/drt.rs`

`gcd_leg()` already routes once per process (`OnceLock`); each new
pin adds at most one or two extra `route_nets` calls on the same
loaded inputs — same cost class as `test_res_hist_step_divergence`.

### 3a. `test_displacer_ripup_divergence` (new)

```rust
let leg = gcd_leg();
let route_with = |ripup: RipupMode| {
    route_nets(&leg.db, &leg.tech, &leg.tracks, &leg.join, LOADED_OPTS,
               &leg.vias,
               &MazeConfig { ripup, ..leg.cfg })
};
let both = route_with(RipupMode::BothParties);
let disp = route_with(RipupMode::Displacer);
```

Assertions:

- `route_digest(&both) == GCD_ROUTE_DIGEST` — `BothParties` **is**
  the shipped default, so the A/B baseline must equal the pinned
  production route. This is the "default routing not changed"
  proof.
- `route_digest(&disp) != route_digest(&both)` — the displacer rule
  moves gcd's route (gcd has a nonzero `iter_prov` tail, so the
  bad-set difference must be exercised). If gcd turns out
  collision-free under displacer, this assert is replaced by an
  `iter_stats` comparison — decide from the run, do not weaken
  silently.
- `disp.iter_stats` `attempted` is **non-increasing** across the
  whole vector (`w[i].attempted >= w[i+1].attempted` for all
  consecutive pairs — the hard iteration's `attempted` is its
  entry `bad.len()`, also ⊆ the previous soft `bad`) — the
  `bad[i+1] ⊆ bad[i]` property from `model.md` §5. Both-parties
  has no such guarantee (a kept net can be pulled back in). This
  is the integration-level bad-set proof; it is the same check
  `maze_census` prints as `iter_progress_monotonic`.
- `disp.iter_stats.last().prov_collisions == 0` — same end-state
  invariant `maze_census` asserts for every route.
- `disp.collisions.is_empty()` — clean end state.

### 3b. `test_displacer_ripup_occ_disabled` (new, cheap)

`OccMode::Disabled` never calls `probe_collisions`, so `displacers`
stays empty and both modes degenerate to `failed`-only `bad`:

```rust
let off = route_nets(..., &MazeConfig {
    occ: OccMode::Disabled,
    ripup: RipupMode::Displacer,
    ..leg.cfg
});
assert_eq!(route_digest(&off), GCD_OCC_OFF_DIGEST);
```

This pins `OccMode::Disabled` byte-identity under the new mode —
the spec's hard constraint. It costs one extra gcd route (same
class as 3a).

### 3c. `test_ripup_res_hist_only_resolution` (unit, maze.rs or tests/drt.rs)

`RipupMode::ResHistOnly` resolution is a pure function of
`cfg.res_hist_step`; pin it without a route:

- `MazeConfig { ripup: ResHistOnly, res_hist_step: 0 }` resolves to
  both-parties — assert by routing the gcd leg once with this cfg
  and comparing `route_digest` to `GCD_ROUTE_DIGEST` (the
  shipped-default route). This doubles as the "res-hist-only keeps
  step-0 identical" proof.
- The `res_hist_step > 0` arm is covered by 3a-style divergence
  only if cheap; otherwise the resolution is a one-line `match`
  and the step-4 measurement leg exercises it end-to-end. Do **not**
  add a picorv32 route for this.

If folding 3c's route into 3a is preferred (one `route_nets` call
serves both asserts), do so — the asserts are on the same `RouteDb`.

### 3d. CLI parse (`main.rs` `cli_drt_parses`)

- `--ripup-mode displacer` parses → `RipupArg::Displacer`.
- Absent flag → `RipupArg::BothParties` (`default_value_t`).
- `--ripup-mode bogus` → `Cli::try_parse_from(...).is_err()`.
- `--ripup-mode res-hist` parses → `RipupArg::ResHist` (name the
  CLI value `res-hist`, not `res-hist-only` — shorter, matches the
  `--res-hist-step` flag it couples to).

## 4. What is NOT pinned (and why)

- **No `GCD_ROUTE_DIGEST` re-pin.** `BothParties` is the default;
  if the shipped digest moves, the default leaked — that is a bug,
  not a re-pin. Only a *card-approved* posture flip (e.g.
  `ResHistOnly` as default) would re-pin, and `ResHistOnly` at
  `res_hist_step = 0` still resolves to both-parties so even that
  flip cannot move the step-0 digest.
- **No picorv32 unit/integration pin.** picorv32 legs are
  `#[ignore]`d runtime measurements (`test_maze_census_picorv32`,
  `test_maze_determinism_picorv32`); the displacer mechanism is
  pinned on gcd + the synthetic fixture. picorv32 evidence comes
  from `measurement.md` legs, not a test.
- **No `route_digest` coverage change.** `RipupMode` is not
  serialized into `RouteDb`/`IterStat` — the mode's effect is
  visible through `iter_stats`/`nets`/`unrouted` as usual. Adding a
  field would move every digest for a config knob; the A/B is done
  by running two configs, not by tagging the output.

## 5. Determinism pin

`test_rayon_route_determinism` already proves threads 1/8/8 agree on
the default (`BothParties`) route. Add one displacer arm to the same
test (or a sibling `test_displacer_rayon_determinism`) running
`RipupMode::Displacer` at threads 1 vs 8 — the `BTreeSet<NetId>` →
`BTreeSet<usize>` → `Vec` ordering must not leak thread-count
nondeterminism into the committed stream. Cheap: reuses `gcd_leg()`
inputs, two extra routes.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (unit pins §1–§2, §3c if placed here)
- `crates/grus-eda-core/tests/drt.rs` (§3a, §3b, §3c, §5)
- `crates/grus-eda/src/main.rs` (§3d)
