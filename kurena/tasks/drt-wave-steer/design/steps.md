# steps — implementation order, verification, commits

Ordered plan for the decided work: mechanism → plumbing → unit
pins → integration pins → measurement legs → docs → verify →
re-card. Each numbered item is one logical commit (Conventional
Commits, English, explicit paths only — never `git add -A`, agent
trailer on every commit). Design-time line numbers drift; names in
`api.md`/`model.md` are the contract.

## Step 0 — Preconditions

- HEAD contains the committed design docs; working tree clean
  except `kurena/tasks/drt-wave-steer/design/`.
- `dev` is the merge base; no rebase, no reset.
- Baseline pins to preserve while `wave_steer` is off:
  `GCD_ROUTE_DIGEST = 0xb5e6912dae8f0634`,
  `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e`, gcd probe literals
  (80/93; 53/36/4), picorv32 literals (unchanged, `#[ignore]`d).

## Step 1 — Mechanism (maze.rs)

Per `model.md`/`api.md` §1–§5:

1. `ATTACH_BLOCK_PRICE` const + `MazeConfig.wave_steer` field +
   `Default` impl.
2. `attach_offer` — the `try_pin_paint` mirror for one node
   (`model.md` §1 enumeration rules; `hits`/`keys` scratch params).
3. `route_one_net`: `wave_steer` param; attempt-constant
   `attach_offers` table build gated on
   `wave_steer && mode == OccMode::Enabled`; pass
   `attach_offers.as_deref()` (as `Option<&[Vec<u32>]>`) into
   `extend_once`.
4. `extend_once`: `attach_offers` + `stats` params; `attach_w`
   build after the `hop` BFS; `surcharge` in the relaxation;
   `steer_paid`/`steer_blocked` census after `found`.
5. `AttachStats`: two fields + `AddAssign` + the `drt: attach`
   timing line.
6. Call sites: `route_prepared` ×2 (`cfg.wave_steer`), probe
   (`false`→param plumbing per `api.md` §6), maze.rs test sites
   (`false`).
7. `main.rs`: `--wave-steer` flag + `MazeConfig` literal field.
8. `cargo check --workspace` then `cargo clippy --workspace
   --all-targets -- -D warnings` — clean before any test run.

**Inertness gate (prove by run before pins)**: with
`wave_steer = false` everywhere, `cargo test --profile verify
-p grus-eda-core --lib` plus the fast `tests/drt.rs` legs must show
*zero* digest/literal movement — `attach_offers` is `None`, the
relaxation adds `0`, `AttachStats` gains only zeroed fields. Any
movement is a bug, not a re-pin.

## Step 2 — Unit pins (maze.rs `#[cfg(test)]`)

Per `tests.md` §1 — the `attach_fx`/`fx_paint` fixture family:

- `test_attach_offer_*` — strict→0, clean→0, foreign→§3.2 score,
  immovable-only→`ATTACH_BLOCK_PRICE`, gate behavior under
  `hard`/`Disabled`.
- `test_extend_once_steer_prefers_clean_attach` — the prove-it-red
  core: a fixture where the nearest attach node is foreign-
  contested and a farther one is clean; assert the steered wave
  reaches the clean node (unsteered reaches the contested one).
  Flip the surcharge off during development to confirm red.
- `test_attach_w_aggregation` — min-over-members, unconnected
  filter, `u32::MAX`→0 mapping.
- `drt_search_inputs_are_sync_send` — extend if the offer table or
  new params need `Sync`/`Send` assertions (they ride inside
  `route_one_net`, already covered — verify, don't assume).

## Step 3 — Integration pins (tests/drt.rs)

Per `tests.md` §2:

- `test_wave_steer_divergence` — steered vs unsteered gcd digests:
  assert they *differ* if measurement shows movement, else assert
  equality with a comment naming why (uniform offers on this
  design). Decide from the Step-4 census numbers, not hope.
- `test_wave_steer_disabled_inert` — `MazeConfig { occ:
  OccMode::Disabled, wave_steer: true, .. }` must reproduce
  `GCD_OCC_OFF_DIGEST` exactly (the §3 gate).
- `test_rayon_route_determinism`-adjacent: steered determinism —
  threads 1 vs 8 digest equality with `wave_steer: true` (new pin
  or extend the existing pattern).
- Probe call sites pass `false` (route ran unsteered) — literals
  unchanged.

## Step 4 — Measurement legs

Per `measurement.md` — this is the evidence the posture card
decides on:

1. **gcd (foreground, verify profile where possible)**:
   `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1` census leg with
   `wave_steer: true` — unrouted census, `route_ms`,
   `iter_prov`/`iter_progress` tails, `drt: attach` steer lines,
   peak RSS. Compare against the committed step-0 baseline
   (`route_ms≈222k` release / verify-profile census values,
   unrouted 80 nets/93 pins, probe literals 53/36/4).
2. **picorv32 (hours — detached, release)**:
   `test_maze_census_picorv32 -- --ignored` with
   `wave_steer` enabled via a test-side config or CLI leg —
   same metric set vs the recorded baseline (unrouted 1,731 →
   post-attach-probes 2,137 per dev's golden; `iter_prov`
   349821,263770,235911,233745×4,0; route_ms ~3.27M ms nice-0;
   RSS ~1.03 GB). **Probe re-run**: `test_unrouted_probe_picorv32`
   is hours-long — run detached with `wave_steer` mirrored; record
   class-count deltas and name any new residual classes.
3. **CLI legs**: `generate_drt_ours.sh gcd` with `--wave-steer`
   for the routed-DEF delta (only if posture moves toward
   default-on — the goldens regenerate via committed scripts,
   never hand-edited).
4. Triage thresholds (pre-registered in `decision.md`):
   default-on candidate iff gcd unrouted improves *and* picorv32
   unrouted does not regress *and* `route_ms` stays within the
   named bound *and* determinism pins hold; otherwise opt-in with
   numbers, or unmerged if even opt-in evidence is negative.

## Step 5 — Docs

Per `docs.md`:

- `docs/results.md` — new dated entry: mechanism, cost model,
  measurement tables (both designs), steer census, probe delta,
  posture outcome, honest residuals.
- `docs/e6-drt.md` §7 — search paragraph + constants table row
  (`ATTACH_BLOCK_PRICE`) + attach-steering sentence.
- `docs/e6-negotiation.md` §3.4 — proposal → landed-design note
  (or "measured, opt-in" / "negative result" per outcome).
- `docs/status.md` — header line only if posture ships.
- `tests/drt.rs` doc comments carrying literals — update only if
  literals re-pin.

## Step 6 — Verify trio

`workflow.toml` order:

1. `cargo test --workspace --profile verify`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --release -p grus-eda-core sta` (needs release
   build + LibreLane container; environment failure → report
   exactly, do not mark verified)

`max_verify_attempts = 3` bounds the self-fix loop.

## Step 7 — Commit audit + re-card

Expected commits: mechanism+plumbing, unit pins, integration
pins, measurement/docs (possibly split legs), docs. Version bump:
workspace `patch` in the same commit as the functional change
(`Cargo.toml`, `Cargo.lock`, `crates/grus-eda/Cargo.toml` dep
requirement — same pattern as prior drt tickets).

Present `kurena show drt-wave-steer` with: verify results,
measurement tables, posture recommendation vs `decision.md`
criteria, named residuals (picorv32 probe-leg runtime, ATTACH_
BLOCK_PRICE sweep status, res_hist×steer interaction caveat).
