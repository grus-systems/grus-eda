# drt-blocker-ext-w3 — Steps

Ordering: **baselines first** in the main checkout (the
routing tree there is v0.18.11 — identical to this worktree's
base), then the one-constant bump + predicate generalization
in the worktree, then serial measurement legs, then the
pre-registered decision gate, then conditional re-pin/revert,
prove-red, DRC, docs.

## Step 0 — baseline legs (main checkout `dev`, pre-change)

`cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda`
(v0.18.11 code). `mkdir -p tests/designs/{gcd,picorv32}/runs/drt-blocker-ext-w3`.
Serial — route_ms honesty:

1. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_gcd_s4 -- --ignored --nocapture`
   (~15 s + probe) → tee `gcd.s4.pre.log`; copy the printed
   `def=…` file to `gcd.s4.pre.def`.
2. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
   (~35–55 min) → tee `picorv32.s4.pre.log`; copy DEF to
   `picorv32.s4.pre.def`.

Verify the pinned v0.18.11 literals reproduce (digest, DEF
xxh3, unrouted totals, `WE| windows=2` fired_iter 8/12) — a
mismatch means the baselines are invalid; stop.

## Step 1 — the bump (worktree, `add:`/`fix:` commit)

`crates/grus-eda-core/src/drt/maze.rs`:

- `ATTACH_EXT_MAX_WINDOWS: u32 = 2 → 3` (~59).
- Comment touch-ups only where they name "second window" as
  the bound (~46–49, ~7741–7743) — defer the *measured*
  rationale wording to Step 8's docs commit if the outcome
  is revert; if keep-3 ships, these comments cite the
  measured marginal gain.
- Symbolic docs (~131, ~971, ~1031, ~1085) need no edit —
  the bound expression already derives from the constant.

`crates/grus-eda-core/tests/drt.rs` + `maze.rs` unit tests:

- Generalize the `attempted`-rise boundary predicates
  (`tests/drt.rs` ~4492–4504;
  `maze.rs` ~14423–14436) to cover every window grant
  boundary up to `ATTACH_EXT_MAX_WINDOWS` — see `tests.md`.
- `maze.rs` ~14437 comment "Both extension windows" →
  window-count-neutral wording.

Quick gates: `cargo test -p grus-eda-core --lib drt::maze`
(watch `test_displacer_ripup_bad_set` — fixture should fire
all 3 windows; `iter_stats.len()` assert is symbolic),
`cargo clippy --workspace --all-targets -- -D warnings`,
then `cargo test --workspace --profile verify` — non-ignored
literals must stay green **except** a legitimate
`GCD_OCC_OFF_DIGEST` move if a third window fires under
`OccMode::Disabled` (audit per `tests.md`; re-pin + disclose
if so — it is an opt-in posture, not shipped default).

Commit the bump separately from docs so the measurement
reads cleanly against it.

## Step 2 — measurement legs (worktree, serial, attended)

Per `measurement.md` — all artifacts into the **main
checkout** `tests/designs/<d>/runs/drt-blocker-ext-w3/`:

1. gcd s4 ×2 (determinism pair).
2. picorv32 s4 (~35–55 min).
3. picorv32 default+steer — one `--exact` invocation.
4. gcd default extract.

Copy committed `.log` extracts into the worktree
`tests/designs/<d>/` **before** any merge can fire.

## Step 3 — decision gate

Extract the `decision.md` inputs (per-posture nets/pins/
route_ms before→after, `WE| windows=` + per-window lines,
wall classes, digests/xxh3, iterations 16→20 iff fired) and
apply D0/D1 → keep-3 or revert. Fill the Outcome section.

## Step 4 — keep-3 branch: re-pin + final green

Re-pin moved s4 literals from green runs only; update stale
comments citing v0.18.11 numbers (AGENTS §7.8); run picorv32
s4 once more to green (measure → re-pin → final cycle).
Controls must already be green from Step 2.

## Step 5 — revert branch

Set the constant back to `2`; confirm gcd s4 reproduces
`0xbf6fb55ad20e38f6` / 17 unrouted / `WE| windows=2` (cheap
prove that `= 2` is the measured state). The generalized
boundary predicates stay — they are correct for any
`MAX_WINDOWS` and cost nothing.

## Step 6 — DRC/antenna

Only if a DEF `xxh3` moved — `measurement.md` Step 6 command
on pre/post s4 DEFs, both designs; compare per-rule
`findings_total` + antenna nets/pins. Byte-identical DEFs ⇒
cite digest equality (optional one-design spot run).

## Step 7 — prove-red

Per `measurement.md` Step 7: keep-3 → `= 2` reverts gcd s4
to the v0.18.11 literal; revert → optionally `= 3` reproduces
identical output on gcd s4. Record both runs.

## Step 8 — docs + version + extracts

- `docs/results.md` — dated entry: the decision rule
  restated, per-window `WE|` outcomes, before/after tables
  (unrouted nets/pins, class recounts, `route_ms`, digests/
  xxh3, iterations, DRC/antenna), marginal gain per added
  route-ms numerically, prove-red, what ran vs not.
- `docs/e6-drt.md` — constants table `ATTACH_EXT_MAX_WINDOWS`
  row (~635): value + measured rationale; the window
  paragraph (~872–884): "`= 2`" → shipped value, "max_iters
  + 2 ·" → derived bound, third-window outcome sentence.
- `docs/e6-negotiation.md` ~366–383 — window bound paragraph:
  same updates (`= 2`/`max_iters + 8` → shipped values).
- `docs/status.md` — header "Last updated" + E6 row residual
  figures if the shipped posture's numbers moved.
- `Cargo.toml` `[workspace.package] version` → **0.18.12**
  (patch) **iff** the final diff touches code — keep-3, the
  generalized predicates, or the `OccMode::Disabled` re-pin.
  A pure revert + docs diff leaves routing code identical to
  v0.18.11: skip the bump and say why in the commit (AGENTS
  §5 ties bumps to functional change).
- Committed extracts (trim to legs actually run):
  `tests/designs/gcd/gcd.drt.blocker-ext-w3.{s4,default}.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w3.{s4,default-steer}.log`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — constant, comments
- `crates/grus-eda-core/tests/drt.rs` — boundary predicate,
  s4 literal re-pins (keep-3 branch only)
- `Cargo.toml` — version bump (conditional, Step 8)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `tests/designs/gcd/gcd.drt.blocker-ext-w3.s4.log`,
  `tests/designs/gcd/gcd.drt.blocker-ext-w3.default.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w3.s4.log`,
  `tests/designs/picorv32/picorv32.drt.blocker-ext-w3.default-steer.log`
- `kurena/tasks/drt-blocker-ext-w3/design/` — these docs

Leg artifacts under `tests/designs/*/runs/drt-blocker-ext-w3/`
are gitignored scratch in the **main checkout** — not part of
the commit.
