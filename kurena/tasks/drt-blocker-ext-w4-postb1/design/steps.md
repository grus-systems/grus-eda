# drt-blocker-ext-w4-postb1 — Steps

Ordering: **baselines first** in the main checkout (the
routing tree there is v0.18.17 — identical to this
worktree's base), then the `= 2` reference legs as
uncommitted scratch, then the one-constant `= 4` bump in the
worktree, then serial `= 4` measurement legs, then the
pre-registered decision gate, then conditional re-pin/revert,
prove-red, DRC, docs.

All legs serial; artifacts in the **main checkout**
`tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/`
(`measurement.md` has the commands and expected literals).

## Step 0 — `= 3` baseline legs (main checkout `dev`, pre-change)

`cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda`
(v0.18.17 code). `mkdir -p tests/designs/{gcd,picorv32}/runs/drt-blocker-ext-w4-postb1`.
Serial — route_ms honesty:

1. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
   (~15 s + probe) → tee `gcd.s4.base.log`; copy the printed
   `def=…` file to `gcd.s4.base.def`.
2. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
   (~50–65 min) → tee `picorv32.s4.base.log`; copy DEF to
   `picorv32.s4.base.def`.

Verify the pinned v0.18.17 literals reproduce (digest, DEF
xxh3, unrouted totals, `WE| windows=3` fired_iter 8/12/16,
`iterations=20`, `NW| w4 owners` 7/1030) — a mismatch means
the baselines are invalid; stop.

## Step 1 — `= 2` reference legs (worktree, uncommitted scratch)

In the worktree: set `ATTACH_EXT_MAX_WINDOWS = 2` — **never
commit this state**. Serial:

1. `test_unrouted_probe_gcd_s4` → `gcd.s4.w2.log`.
2. `test_unrouted_probe_picorv32_s4` (~35–50 min, 16 iters)
   → `picorv32.s4.w2.log`.

Evidence harvested per `decision.md`: `WE| windows` (expect
2, fired iters 8/12, `iterations=16`), unrouted nets/pins,
`route_ms`, `route_digest`, DEF `xxh3` — the `G3_p`
inputs. Literal asserts fail by design; the printed numbers
are the measurement.

Then set the constant to `= 4` — at this point `git diff`
must show only the `maze.rs` constant line (`= 2` → `= 4`;
the `= 2` state itself never appears in any commit). Step 2
then adds the comment touch-ups before committing.

## Step 2 — the `= 4` bump (worktree, dedicated commit)

`crates/grus-eda-core/src/drt/maze.rs`:

- `ATTACH_EXT_MAX_WINDOWS: u32 = 3 → 4` (~60).
- Comment touch-ups only where they name a specific window
  count as the bound — audit; the constant's doc comments
  (~46–60, ~131–135, ~1237, ~1253, ~1297, ~1351) are
  symbolic/generic and need no edit. Defer the *measured*
  rationale wording to Step 9's docs commit if the outcome
  is revert; if keep-4 ships, these comments cite the
  measured marginal gain.

`crates/grus-eda-core/tests/drt.rs` + `maze.rs` unit tests:

- The generalized `attempted`-rise boundary predicates
  (`tests/drt.rs` ~6186–6189;
  `maze.rs` ~15348–15360) are already symbolic in
  `ATTACH_EXT_MAX_WINDOWS` — **no edit expected**; verify
  they cover the iter-20 boundary (`max_iters=8`, grant=4 →
  iters 8/12/16/20) and the toy fixture's iters 3/7/11/15.
- `maze.rs` ~15362 comment "Every extension window really
  fired" stays accurate — confirm the fixture really fires
  all 4 (see `tests.md`).
- `wave_neg_census`'s §6 comment (~3796–3799) says "under
  `= 3` … exactly the input `= 4` would see" — under shipped
  `= 4` that parenthetical is stale; reword value-agnostically
  ("the input the next window would see") **in this commit**
  so comments stay truthful if keep-4 ships (on the revert
  branch Step 6 restores the original wording for strict
  byte-identity).

Quick gates: `cargo test -p grus-eda-core --lib drt::maze`
(watch `test_displacer_ripup_bad_set` — fixture should fire
all 4 windows; `iter_stats.len()` assert is symbolic,
3 + 4·4 = 19 under the toy `max_iters=3`), `cargo clippy
--workspace --all-targets -D warnings`, then `cargo test
--workspace --profile verify` — non-ignored literals must
stay green **except** a legitimate `GCD_OCC_OFF_DIGEST` move
if a fourth window fires under `OccMode::Disabled` (audit
per `tests.md`; re-pin + disclose if so — it is an opt-in
posture, not shipped default). The s4 probe legs are
`#[ignore]`d — the verify suite cannot see their literals;
the measurement legs are their tripwire.

Commit the bump separately from docs so the measurement
reads cleanly against it.

## Step 3 — `= 4` measurement legs (worktree, serial, attended)

Per `measurement.md` — all artifacts into the **main
checkout** `tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/`:

1. gcd s4 ×2 (determinism pair) → `gcd.s4.w4.log`,
   `gcd.s4.det.log`.
2. picorv32 s4 run 1 → `picorv32.s4.w4.log`; run 2 →
   `picorv32.s4.det.log` — **required whenever window 4
   fired** (2 processes per changed posture, both branches).
3. picorv32 default+steer — one `--exact` invocation →
   `picorv32.default-steer.w4.log`.
4. gcd default extract → `gcd.default.w4.log`.

Copy committed `.log` extracts into the worktree
`tests/designs/<d>/` **before** any merge can fire.

## Step 4 — decision gate

Extract the `decision.md` inputs (per-posture nets/pins/
route_ms for all three states, `WE| windows=` + per-window
lines, wall classes, digests/xxh3, iterations per state,
`G3_p`/`G4_p`/`G4/G3` ratios with provenance) and apply
D0/D1 → keep-4 or revert. Fill the Outcome section of
`decision.md` and the `docs/results.md` table.

## Step 5 — keep-4 branch: re-pin + final green

Re-pin moved s4 literals from green runs only; update stale
comments citing v0.18.17 numbers (AGENTS §7.8); the picorv32
s4 second run doubles as determinism + final-green. Controls
must already be green from Step 3.

## Step 6 — revert branch

Set the constant back to `3` **and restore the
`wave_neg_census` comment wording from Step 2** — the
acceptance's "final tree byte-identical to v0.18.17" is
strict: `maze.rs` and `tests/drt.rs` must diff-clean against
the v0.18.17 blobs (the neutral comment wording is *also*
correct under `= 3`, but byte-identity is the cleaner proof
— the measurement, not a comment, is the deliverable).
Confirm `git diff` on `maze.rs`/`tests/drt.rs` is empty.
Optionally run gcd s4 once in the worktree at `= 3` to
confirm the v0.18.17 literals reproduce outside the main
checkout (~15 s). Record "3 is the measured sweet spot on
the post-B1 tree" in `docs/results.md`.

## Step 7 — DRC/antenna

Only if a DEF `xxh3` moved — `measurement.md` Step 5 command
on base/w4 s4 DEFs, both designs; compare per-rule
`findings_total` + antenna nets/pins. Byte-identical DEFs ⇒
cite digest equality (optional one-design spot run).

## Step 8 — prove-red

Per `measurement.md` Step 6: keep-4 → `= 3` reverts gcd s4
to the v0.18.17 literal; revert → the `= 3` legs' literal
reproduction is the proof. Record both runs.

## Step 9 — docs + version + extracts

- `docs/results.md` — dated entry: the decision rule
  restated, the `G3_p` provenance (= 2/= 3 same-session
  post-B1 pair, or the pre-registered w3 fallback), per-window
  `WE|` outcomes for all three states, before/after tables
  (unrouted nets/pins, class recounts, `route_ms`, digests/
  xxh3, iterations per state, `NW|` deltas), marginal gains
  per added route-second **and** the `G4/G3` efficiency
  ratio numerically, prove-red, what ran vs not.
- `docs/e6-drt.md` — constants table `ATTACH_EXT_MAX_WINDOWS`
  row (~635): value + measured rationale; the window
  paragraph (~872–895): "(= 3 since `drt-blocker-ext-w3`,
  re-confirmed as the measured bound by
  `drt-blocker-ext-w4`)" → post-B1 outcome, "max_iters + 3 ·"
  → derived bound (max_iters + 16 if kept), post-B1
  fourth-window outcome sentence, measured chain extended
  with the post-B1 `extend_clean_miss` numbers.
- `docs/e6-negotiation.md` ~366–383 — window bound
  paragraph: same updates.
- `docs/status.md` — header "Last updated" + E6 row residual
  figures if the shipped posture's numbers moved (keep-4);
  on revert the v0.18.17 figures stand — record the
  measurement conclusion in the header line instead.
- `Cargo.toml` `[workspace.package] version` → **0.18.18**
  (patch) **iff** the final diff touches code — keep-4's
  constant or an `OccMode::Disabled`/fixture re-pin. A pure
  revert leaves code+tests identical to v0.18.17: skip the
  bump and say why in the commit (AGENTS §5 ties bumps to
  functional change).
- Committed extracts (trim to legs actually run):
  `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.{base,w2,w4}.s4.log`,
  `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.default.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.{base,w2,w4}.s4.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.default-steer.log`
  (plus `*.det.log` extracts if a dedicated determinism leg
  ran — see `docs.md`).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — constant, comments
- `crates/grus-eda-core/tests/drt.rs` — s4 literal re-pins
  (keep-4 branch only) + `wave_neg_census` comment touch-up
- `Cargo.toml` — version bump (conditional, Step 9)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `tests/designs/gcd/gcd.drt.blocker-ext-w4-postb1.*.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w4-postb1.*.log`
- `kurena/tasks/drt-blocker-ext-w4-postb1/design/` — these docs

Leg artifacts under `tests/designs/*/runs/drt-blocker-ext-w4-postb1/`
are gitignored scratch in the **main checkout** — not part of
the commit.
