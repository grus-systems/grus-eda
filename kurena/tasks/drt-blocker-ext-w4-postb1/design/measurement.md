# drt-blocker-ext-w4-postb1 — Measurement plan

All run artifacts land in the **main checkout**
`tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/`
(gitignored scratch that survives the worktree's deletion —
kurena#39). Never leave needed outputs only under
`.kurena/wt/`. Committed `.log` extracts are copied back
into the worktree's `tests/designs/<d>/` before merge can
fire.

Legs are **serial** — `route_ms` is single-process wall time
and concurrent picorv32-scale routes inflate it (the
`drt-wave-steer-bounded` recorded baseline was once
contention-inflated ~4×). Avoid running the verify suite or
other heavy legs alongside a picorv32 leg. All three constant
states (`= 3` baseline, `= 2` reference, `= 4` candidate) run
in **one attended session** so every `route_ms` delta the
gate consumes is same-session.

## Artifact conventions (per leg)

- stdout+stderr teed to
  `tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/<d>.s4.<state>.log`
  where `<state>` ∈ `base` (= 3), `w2` (= 2), `w4` (= 4),
  `det` (determinism re-run); controls to
  `<d>.default[-steer].w4.log`.
- The s4 legs emit their DEF to
  `$TMPDIR/grus-drt-emit-<pid>-<tag>.def` (path printed as
  `def=…` in the log) — copy it immediately after the leg to
  `runs/drt-blocker-ext-w4-postb1/<d>.s4.<state>.def` for the
  DRC comparison (only `base`/`w4` DEFs are needed; `w2` is
  reference-only).
- `route_ms=`, `route_digest=`, `WE|`/`WB|`/`WX|`/`WD|`/`NW|`
  census lines, unrouted nets/pins, class recounts, and the
  DEF `xxh3=` line are the evidence surface — all already
  printed by the existing legs; **no instrumentation is
  added**.
- The `= 2` and `= 4` legs fail literal asserts **by design**
  when the route moves — every census line and the
  `def=…xxh3=` print land before the first literal assert
  (`tests/drt.rs` ~5266/~5540), so one failing run captures
  the full measurement. The printed numbers are the
  evidence; re-pin from green re-runs only (keep-4 branch).

## Step 0 — `= 3` baselines (main checkout `dev`, v0.18.17 code)

`dev` in the main checkout is the same routing tree as this
worktree's base. Run **before** worktree changes; serial:

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
mkdir -p tests/designs/gcd/runs/drt-blocker-ext-w4-postb1 \
         tests/designs/picorv32/runs/drt-blocker-ext-w4-postb1
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/gcd/runs/drt-blocker-ext-w4-postb1/gcd.s4.base.log
# then picorv32 s4 (~50–65 min):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/picorv32/runs/drt-blocker-ext-w4-postb1/picorv32.s4.base.log
```

Copy each leg's printed `def=…` file to
`runs/drt-blocker-ext-w4-postb1/<d>.s4.base.def` immediately
after it finishes.

Expected literals (the post-B1 v0.18.17 pins — fail ⇒
baselines invalid, stop):

gcd s4 `route_digest=0x85ac2f39ccdef8b8`, unrouted 10 nets /
12 pins, `WE| windows=3` (fired iters 8, 12, 16), DEF
`xxh3=0xd8e88abc9f07d2a6`, `NW| w4 owners=7`;
picorv32 s4 `route_digest=0x3d563ebdfa3a9637`, unrouted
752 nets / 2,536 pins, `WE| windows=3`, DEF
`xxh3=0x36a34e976aafe4e7`, `NW| w4 owners=1030`; `route_ms`
session-dependent (picorv32 s4 ≈ 3.0–4.1M ms observed — the
number that matters is the same-session delta).

**Skipped baselines (deliberate)**: gcd default —
`test_unrouted_probe_gcd` is non-ignored and runs inside
`cargo test --workspace --profile verify` on both trees; its
pinned literals (`GCD_ROUTE_DIGEST = 0x9e55ce1b47630d34`)
are the baseline. Its census extract is still taken
post-change (Step 3) for the committed `.log`.

## Step 1 — `= 2` reference legs (worktree, scratch flip)

In the worktree (clean at v0.18.17 = `= 3`): set
`ATTACH_EXT_MAX_WINDOWS = 2` — **uncommitted scratch state,
never committed** (decision.md: the `= 2` legs isolate the
post-B1 window-3 marginal for `G3_p`). Run serial:

```sh
# worktree cwd:
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/drt-blocker-ext-w4-postb1
MAIN=/Users/q0tzly/dev/github.com/grus-systems/grus-eda
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee $MAIN/tests/designs/gcd/runs/drt-blocker-ext-w4-postb1/gcd.s4.w2.log
# then picorv32 s4 (~35–50 min — 16 iterations, no window 3):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee $MAIN/tests/designs/picorv32/runs/drt-blocker-ext-w4-postb1/picorv32.s4.w2.log
```

Expected evidence (not literals — asserts fail by design):
`WE| windows=2` with fired iters 8/12, `iterations=16`,
unrouted nets ≥ the `= 3` baseline's (window 3's post-B1
gain absent), a distinct `route_digest`/DEF `xxh3`, and the
`NW| w4_*` lines now reporting the would-be **window-3**
input (semantics per `tests.md`). If `WE| windows < 2` on a
posture the marginal is not isolated → decision.md's
fallback (`G3_p` from committed w3 numbers + caveat).

Then set the constant to `= 4` and proceed to Step 2 — the
`= 2` state must never appear in a commit (`git diff` should
show only the constant while flipped; restore to 3 before
any unrelated commit if interrupted).

## Step 2 — `= 4` bump + quick gates (worktree)

`ATTACH_EXT_MAX_WINDOWS` 3 → 4 plus comment/doc touch-ups
(`steps.md` Step 2). Quick gates — `cargo test -p grus-eda-core
--lib drt::maze`, `cargo clippy --workspace --all-targets -D
warnings`, `cargo test --workspace --profile verify` —
non-ignored literals must stay green **except** a legitimate
`GCD_OCC_OFF_DIGEST` move if a fourth window fires under
`OccMode::Disabled` (audit per `tests.md`; re-pin + disclose
if so — opt-in posture, not shipped default). Commit the
bump separately from docs.

## Step 3 — `= 4` measurement legs (worktree, serial, attended)

```sh
# gcd s4 twice — measurement + determinism (~15 s each + probe):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd_s4 -- --ignored --nocapture \
  2>&1 | tee $MAIN/tests/designs/gcd/runs/drt-blocker-ext-w4-postb1/gcd.s4.w4.log
# (repeat → gcd.s4.det.log)

# picorv32 s4 run 1 (~55–70 min — 24 iterations if window 4 fires):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_picorv32_s4 -- --ignored --nocapture \
  2>&1 | tee $MAIN/tests/designs/picorv32/runs/drt-blocker-ext-w4-postb1/picorv32.s4.w4.log
# picorv32 s4 run 2 — determinism, REQUIRED whenever window 4
# fired (acceptance: 2 processes per changed posture) — on
# keep-4 this doubles as the final-green re-pin run:
#   → picorv32.s4.det.log (or .w4.green.log)

# picorv32 default+steer — ONE --exact invocation so the
# shared OnceLock routes once (~46 min route + 2 probes):
cargo test --release -p grus-eda-core --test drt -- \
  --ignored --exact --nocapture \
  test_unrouted_probe_picorv32 test_unrouted_probe_picorv32_steer \
  2>&1 | tee $MAIN/tests/designs/picorv32/runs/drt-blocker-ext-w4-postb1/picorv32.default-steer.w4.log

# gcd default control extract (fast; also covered by verify):
cargo test --release -p grus-eda-core --test drt \
  test_unrouted_probe_gcd -- --nocapture \
  2>&1 | tee $MAIN/tests/designs/gcd/runs/drt-blocker-ext-w4-postb1/gcd.default.w4.log
```

Note the `--exact` pairing: filter `test_unrouted_probe_picorv32`
alone substring-matches `_steer` **and** `_s4`; `--exact` with
the two full names runs exactly the default+steer pair (the
committed `*.default-steer.log` precedent).

If window 4 fires on an s4 posture, that leg's literal
asserts fail **by design** — the printed numbers are the
measurement; re-pin from the green re-run (keep-4 branch,
`steps.md` Step 5). If it does not fire on a posture, every
literal reproduces v0.18.17 and that leg is green on the
first try — that *is* the per-posture D0 evidence.

## Step 4 — conditional re-pin (keep-4 branch only)

Re-pin moved literals in `test_unrouted_probe_{gcd,picorv32}_s4`
from green runs only — `route_digest`, `*_DEF_XXH3`, unrouted
nets/pins, `WB|`/`WE|`/`WD|`/`NW|` aggregates (including
`ext_windows` 3→4, per-window lines, `ext_commit_hi` 20→24,
wall-class counts, the `w4_*` lines whose referent shifts to
the would-be 5th window), crosstab cells, class counts,
commit-iter ranges — recording old → new in the commit
message + `docs/results.md` (AGENTS §7.8). The re-pin
surface is large this time: postb1's `NW|` pins (~45 fields
per leg) join the pre-existing `WB|`/`WE|`/`WD|`/crosstab
set. Then run each changed posture once more to green — the
picorv32 s4 second process doubles as the determinism leg.
Vacuous/revert branches skip this entirely.

## Step 5 — DRC/antenna (only if a DEF changed)

If any s4 DEF `xxh3` moved (expected on keep-4; vacuous on
revert/D0), run on **baseline and `= 4`** DEFs for both
designs:

```sh
PDK=~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
./target/release/grus-eda drc \
  --tlef $PDK/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef   $PDK/lef/sky130_fd_sc_hd.lef \
  --def   tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/<d>.s4.<base|w4>.def \
  --reference tests/designs/<d>/<d>.drc.reference.json \
  --json  tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/<d>.s4.<base|w4>.drc.json
```

Compare `findings_total` per rule + the JSON `antenna` block
(violating nets/pins) vs the same-posture `= 3` baseline DEF —
the acceptance's "no new DRC/antenna findings" surface
(50-rule lef_expressible subset + `check_antennas`-equivalent;
the committed comparison bar per prior tickets — OpenROAD-side
DRC is not run). If DEFs are byte-identical (D0 or revert),
digest/xxh3 equality is the proof; a spot DRC run on one
design is optional per precedent.

## Step 6 — prove-red (AGENTS §7.7)

- **Keep-4 shipped**: set `ATTACH_EXT_MAX_WINDOWS = 3`, run
  gcd s4 — `route_digest` must revert to
  `0x85ac2f39ccdef8b8` / unrouted 10 / `WE| windows=3`
  (fired iters 8, 12, 16 — the v0.18.17 route exactly),
  proving window 4 is what moved the route. Restore `= 4`,
  re-run green.
- **Revert outcome**: the tree already ships `= 3`; the
  `= 3` legs' literal reproduction (Step 0, plus the verify
  suite's non-ignored legs) is the proof. Optionally run
  gcd s4 once in the **worktree** at `= 3` to confirm the
  literals reproduce outside the main checkout (~15 s).
- Either way record both runs in `docs/results.md`.

## Determinism

- gcd s4 `= 4` ×2 (Step 3) must reproduce identical
  `route_digest` + DEF `xxh3`.
- picorv32 s4: whenever `W4` fired, **two separate-process
  `= 4` runs are required on both branches** — the K-gate
  numbers rest on them (acceptance: identical digests across
  2 processes per changed posture). On keep-4 the second
  run is the final-green re-pin leg; on revert it is a
  dedicated `picorv32.s4.det.log` leg (~55–70 min — budgeted).
- If `= 4` did not fire on a posture, its output is
  bit-identical to baseline — single leg suffices (the
  literal reproduction IS the proof).
- `test_maze_determinism{,_picorv32}`,
  `test_unrouted_probe_deterministic_gcd`,
  `test_emit_determinism` green inside the verify suite —
  `RouteDb` `PartialEq` covers `blocker_ext`, so the fourth
  `ExtWindowReport` must construct deterministically.
