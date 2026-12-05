# drt-blocker-ext-w4 — Steps

Ordering: **baselines first** in the main checkout (the
routing tree there is v0.18.12 — identical to this worktree's
base), then the one-constant bump in the worktree, then serial
measurement legs, then the pre-registered decision gate, then
conditional re-pin/revert, prove-red, DRC, docs.

## Step 0 — baseline legs (main checkout `dev`, pre-change)

`cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda`
(v0.18.12 code). `mkdir -p tests/designs/{gcd,picorv32}/runs/drt-blocker-ext-w4`.
Serial — route_ms honesty:

1. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
   (~15 s + probe) → tee `gcd.s4.pre.log`; copy the printed
   `def=…` file to `gcd.s4.pre.def`.
2. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
   (~45 min) → tee `picorv32.s4.pre.log`; copy DEF to
   `picorv32.s4.pre.def`.

Verify the pinned v0.18.12 literals reproduce (digest, DEF
xxh3, unrouted totals, `WE| windows=3` fired_iter 8/12/16,
`iterations=20`) — a mismatch means the baselines are invalid;
stop.

## Step 1 — the bump (worktree, `fix:` commit)

`crates/grus-eda-core/src/drt/maze.rs`:

- `ATTACH_EXT_MAX_WINDOWS: u32 = 3 → 4` (~60).
- Comment touch-ups only where they name a specific window
  count as the bound — audit; the constant's doc comments
  (~46–60, ~131–135, ~963–972, ~988, ~1032, ~1085–1093) are
  symbolic/generic and need no edit. Defer the *measured*
  rationale wording to Step 8's docs commit if the outcome
  is revert; if keep-4 ships, these comments cite the
  measured marginal gain.

`crates/grus-eda-core/tests/drt.rs` + `maze.rs` unit tests:

- The w3-generalized `attempted`-rise boundary predicates
  (`tests/drt.rs` ~4496–4508;
  `maze.rs` ~14424–14440) are already symbolic in
  `ATTACH_EXT_MAX_WINDOWS` — **no edit expected**; verify they
  cover the iter-20 boundary (`max_iters=8`, grant=4 →
  iters 8/12/16/20) and the toy fixture's iters 3/7/11/15.
- `maze.rs` ~14441 comment "Every extension window really
  fired" stays accurate — confirm the fixture really fires
  all 4 (see `tests.md`).

Quick gates: `cargo test -p grus-eda-core --lib drt::maze`
(watch `test_displacer_ripup_bad_set` — fixture should fire
all 4 windows; `iter_stats.len()` assert is symbolic,
3 + 4·4 = 19), `cargo clippy --workspace --all-targets --
-D warnings`, then `cargo test --workspace --profile verify`
— non-ignored literals must stay green **except** a
legitimate `GCD_OCC_OFF_DIGEST` move if a fourth window fires
under `OccMode::Disabled` (audit per `tests.md`; re-pin +
disclose if so — it is an opt-in posture, not shipped
default). The s4 probe legs are `#[ignore]`d — the verify
suite cannot see their literals; the measurement legs are
their tripwire.

Commit the bump separately from docs so the measurement
reads cleanly against it.

## Step 2 — measurement legs (worktree, serial, attended)

Per `measurement.md` — all artifacts into the **main
checkout** `tests/designs/<d>/runs/drt-blocker-ext-w4/`:

1. gcd s4 ×2 (determinism pair).
2. picorv32 s4 (~45 min).
3. picorv32 default+steer — one `--exact` invocation.
4. gcd default extract.

Copy committed `.log` extracts into the worktree
`tests/designs/<d>/` **before** any merge can fire.

## Step 3 — decision gate

Extract the `decision.md` inputs (per-posture nets/pins/
route_ms before→after, `WE| windows=` + per-window lines,
wall classes, digests/xxh3, iterations 20→24 iff fired,
`G4_p`/`G3_p` ratios) and apply D0/D1 → keep-4 or revert.
Fill the Outcome section.

## Step 4 — keep-4 branch: re-pin + final green

Re-pin moved s4 literals from green runs only; update stale
comments citing v0.18.12 numbers (AGENTS §7.8); run picorv32
s4 once more to green (measure → re-pin → final cycle).
Controls must already be green from Step 2.

## Step 5 — revert branch

Set the constant back to `3`; confirm gcd s4 reproduces
`0xb3eefae28e7839d1` / 12 unrouted / `WE| windows=3`
(fired iters 8, 12, 16) — the cheap prove that `= 3` is the
measured state. Record "3 is the measured sweet spot" in
`docs/results.md`.

## Step 6 — DRC/antenna

Only if a DEF `xxh3` moved — `measurement.md` Step 6 command
on pre/post s4 DEFs, both designs; compare per-rule
`findings_total` + antenna nets/pins. Byte-identical DEFs ⇒
cite digest equality (optional one-design spot run).

## Step 7 — prove-red

Per `measurement.md` Step 7: keep-4 → `= 3` reverts gcd s4
to the v0.18.12 literal; revert → optionally `= 4` reproduces
identical output on gcd s4. Record both runs.

## Step 8 — docs + version + extracts

- `docs/results.md` — dated entry: the decision rule
  restated, per-window `WE|` outcomes, before/after tables
  (unrouted nets/pins, class recounts, `route_ms`, digests/
  xxh3, iterations, DRC/antenna), marginal gain per added
  route-ms **and** the `G4/G3` efficiency ratio numerically,
  prove-red, what ran vs not.
- `docs/e6-drt.md` — constants table `ATTACH_EXT_MAX_WINDOWS`
  row (~635): value + measured rationale; the `MAX_ITERS`
  row's derived bound stays symbolic — verify it still reads
  correctly; the window paragraph (~872–887): "= 3 since
  `drt-blocker-ext-w3`" → shipped value, "max_iters + 3 ·"
  → derived bound (max_iters + 16 if kept), fourth-window
  outcome sentence, measured chain arrows extended.
- `docs/e6-negotiation.md` ~366–386 — window bound paragraph:
  same updates (`= 3`/`max_iters + 12` → shipped values,
  measured fourth-window sentence).
- `docs/status.md` — header "Last updated" + E6 row residual
  figures if the shipped posture's numbers moved (keep-4);
  on revert the v0.18.12 figures stand — record the
  measurement conclusion in the header line instead.
- `Cargo.toml` `[workspace.package] version` → **0.18.13**
  (patch) **iff** the final diff touches code — keep-4's
  constant or an `OccMode::Disabled`/fixture re-pin. A pure
  revert leaves routing code identical to v0.18.12: skip the
  bump and say why in the commit (AGENTS §5 ties bumps to
  functional change).
- Committed extracts (trim to legs actually run):
  `tests/designs/gcd/gcd.drt.blocker-ext-w4.{s4,default}.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w4.{s4,default-steer}.log`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — constant, comments
- `crates/grus-eda-core/tests/drt.rs` — s4 literal re-pins
  (keep-4 branch only)
- `Cargo.toml` — version bump (conditional, Step 8)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `tests/designs/gcd/gcd.drt.blocker-ext-w4.s4.log`,
  `tests/designs/gcd/gcd.drt.blocker-ext-w4.default.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w4.s4.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w4.default-steer.log`
- `kurena/tasks/drt-blocker-ext-w4/design/` — these docs

Leg artifacts under `tests/designs/*/runs/drt-blocker-ext-w4/`
are gitignored scratch in the **main checkout** — not part of
the commit.
