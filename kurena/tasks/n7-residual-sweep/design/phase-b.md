# Phase B — at most one bounded fix

Runs **iff** Phase A produced ≥1 `bounded-fixable` verdict.
Selection and gates are pre-registered in `preregistration.md`
§3 — this document is the execution protocol.

## 1. Selection

Apply `preregistration.md` §3 ordering (magnitude vs tolerance →
boundedness → control risk → inventory number). Record the
selection + the demoted candidates' verdicts in `census.md`
before writing any code.

## 2. Fix requirements

The shipped diff must:

- address the **named mechanism** from the census row (one-sentence
  description exists before coding);
- be bounded (single-module scale; no new subsystems, no golden
  format changes);
- carry **golden re-pins with prove-red** where committed goldens
  move: break the new behavior → affected test(s) red → restore
  → green (AGENTS.md §7 rule 7). If no committed golden moves,
  prove-red applies to the new/changed assertion or leg instead —
  name which.
- include the **version bump** in `[workspace.package] version`
  in the *same commit* (patch bump while 0.x — repo rule).

## 3. Gates (all must hold before landing)

| gate | check |
|------|-------|
| magnitude vs tolerance | the census row's measured delta is real (not sub-print-precision) and the fix moves it toward the bound, not past it |
| controls — gcd | `power --vcd tests/designs/gcd/power/gcd.vcd` leg: `inst_feed_total_w`-class total stays within the +0.5 %-class documented bound vs OR feed (1.036152e-3 W); group table recorded |
| controls — picorv32 | `power` leg: `inst_feed_total_w` not regressed vs 1.4380144e-2 W (−0.11 % class); a *big* move is a red flag even if tests pass — investigate before landing |
| E8 gate | `cargo test -p grus-eda-core --test irdrop` green (the `test_n7_power_decomposition` diagnostic + structural asserts) |
| goldens | every moved golden re-pinned via its committed generator script run as written (`generate_activity_ref.sh` / `generate_when_ref.sh` / etc.), `git diff` on the golden explained cell-by-cell in `docs/results.md` |
| determinism | every changed-behavior leg `cmp`-clean ×2 |
| workspace | `cargo test --workspace --profile verify` green; `cargo clippy --workspace --all-targets -- -D warnings` clean |

If any gate fails: the item is demoted to `named-residual-sharpen`
(measurement-only landing for it too) — do **not** iterate into a
second fix attempt on the same item beyond one bounded revision;
record the failed attempt in `docs/results.md`.

## 4. Landing shapes

### 4a. Fix lands

- `crates/` diff + version bump + golden re-pins (if any) +
  test updates, one logical commit (repo commit rules: English
  Conventional Commit, agent trailer).
- `census.md` verdicts finalized (fixed item → resolved;
  others → their Phase-A verdicts).
- `docs/results.md`: Phase-A census entry + Phase-B fix entry
  (mechanism, before/after numbers, prove-red record, controls,
  runtimes, failed legs).
- `docs/status.md` N7 row + `docs/roadmap.md`: residual text
  updated — fixed item removed/sharpened, remaining items carry
  their sharpened names+magnitudes.

### 4b. Measurement-only (no fix, or fix failed gates)

- No `crates/` change, no version bump.
- `census.md` verdicts finalized; `docs/results.md` carries the
  full census table + leg table; `docs/status.md`/`docs/roadmap.md`
  get sharpened residual text per verdict.
- Ephemeral instrumentation reverted; `git status` clean of
  `crates/` and `tests/` (except committed `mbwu.*` fixture if
  item 5's measurement justified keeping it — decide by whether
  the fixture is referenced by a committed test/probe; a
  measurement-only fixture with no consumer is deleted, not
  committed).

## 5. Prove-red protocol (fix lands)

1. Write/adjust the test or golden assertion that pins the new
   behavior.
2. Break the fix (revert the core hunk, keep tests) → run the
   pinned test → confirm red.
3. Restore → green.
4. Record the break/restore in `docs/results.md` (the
   `n7-cyclic-iterate`/`ap4` precedent).

For golden re-pins: regenerate via the committed script, `git
diff` the golden, and confirm the delta direction matches the
mechanism (e.g. a precedence swap moves exactly the overlapping
pins' sources, nothing else).

## Files

- `crates/grus-eda-core/src/activity.rs`,
  `crates/grus-eda-core/src/power.rs` — the fix (Phase B only).
- `crates/grus-eda-core/tests/` — golden/test re-pins if moved.
- `tests/designs/microbench/` — committed `mbwu.*` + generator
  only if item 5's fix needs the golden.
- `Cargo.toml`, `Cargo.lock` — version bump, same commit.
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md`,
  `kurena/tasks/n7-residual-sweep/design/census.md`.
