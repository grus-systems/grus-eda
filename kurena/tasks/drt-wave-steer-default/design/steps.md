# steps — implementation order and gates

Ordered so the flip lands with its pins *and* the fixtures they
invalidate, the opt-out proof runs against the pre-flip golden
before it is overwritten, and docs record measured outcomes only.
Commit-sized units; measurement legs commit artifacts incrementally
(`measurement.md`).

Golden files are test fixtures: a commit that flips the default
must carry the regenerated fixtures in the same commit or the suite
is red at that commit. Runtime ordering (M2 before M3) is a
*verification* order, not a commit boundary — both run against the
same working tree before the flip commit is cut.

## Step 0 — preconditions (no code)

- Worktree clean; `cargo test -p grus-eda-core --test drt`
  (non-ignored) baseline green on this branch.
- Record the pre-flip golden DEF identity:
  `git show HEAD:tests/designs/gcd/gcd.drt.ours.routed.def | shasum`
  — M2's byte-identity target (also lets `cmp` run after regen if
  needed).
- Confirm PDK/`~/.ciel` for the release CLI leg and Colima for the
  container check (AGENTS §2) — needed at Steps 2–3.

## Step 1 — flip + pins + fixtures (one commit, `0.18.0`)

Code and pins land together; fixtures regenerate in the same commit
after the legs below verify them.

- `maze.rs`: `Default::wave_steer` → `true`; field doc rewritten.
- `main.rs`: `no_wave_steer` flag + mutual `overrides_with`,
  `MazeConfig` literal resolution, help text, `cli_drt_parses`.
- `tests/drt.rs`: `steer_leg_for`→`leg_for` dedup (+ delete the two
  steer `OnceLock`s), `GCD_ROUTE_DIGEST` re-pin + new
  `GCD_ROUTE_DIGEST_OFF`, probe arg mirroring, re-pinned literals
  per `model.md` §5, explicit-OFF fixture pins per `tests.md` §4,
  `test_wave_steer_divergence` OFF arm, doc comments.
- `tests/designs/generate_drt_ours.sh` header comment (~L11): the
  "CLI defaults … are the contract" enumeration gains `wave_steer`
  (now default-on) — comment-only, keeps the script's stated
  contract honest.
- `Cargo.toml`/`Cargo.lock`: `0.17.9` → `0.18.0`.

Then, still uncommitted, run the verification legs in order:

1. **Build + suite pass A** — `cargo test --workspace --profile
   verify`: golden-dependent tests are expected red here (steered
   emit vs OFF golden); everything else must be green, including
   the verify-by-run items (`test_displacer_ripup_divergence`,
   `test_res_hist_step_divergence`, maze.rs unit tests,
   `test_unrouted_probe_gcd` re-pins). A red non-golden test = fix
   the pin or the fallback (`tests.md` §5) before proceeding.
   `cargo clippy --workspace --all-targets -- -D warnings` green.
2. **M1** — release `test_maze_census` + `test_unrouted_probe_gcd`
   → filtered extract `gcd.drt.wave-steer-default.smoke.log`.
   Digest `0x9e55…` / 199 / 70 must match — mismatch stops the card.
3. **M2** — release CLI `--no-wave-steer` leg → `cmp` output DEF vs
   `git show HEAD:tests/designs/gcd/gcd.drt.ours.routed.def` →
   filtered extract `gcd.drt.wave-steer-default.off.log`.
   Byte-diff = stop (opt-out does not reproduce OFF).
4. **M3** — `generate_drt_ours.sh gcd` (self-DRC tolerance 0 —
   findings = stop-and-investigate) then `check_drt_ours.sh gcd`
   (container) → steered `gcd.drt.ours.routed.def` +
   `gcd.drt.ours.reference.json` + `gcd.drt.wave-steer-default.
   golden.log` extract.
5. **Suite pass B** — `cargo test --workspace --profile verify`
   fully green against the regenerated fixtures.

Commit Step 1: code + pins + version + regenerated goldens + M1/M2/
M3 extracts. clippy green.

## Step 2 — M4/M5 optional picorv32 (commits per leg, only if runtime allows)

- M4: `cargo test --release -p grus-eda-core --test drt
  test_maze_census_picorv32 test_unrouted_probe_picorv32 --
  --ignored --nocapture` (ONE invocation — shared `OnceLock`) →
  extract `picorv32.drt.wave-steer-default.smoke.log` → commit.
  Expected `0x8d2f…` / 4,930 / 1,814.
- M5: `generate_drt_ours.sh picorv32` + `check_drt_ours.sh
  picorv32` → commit; re-pin `PINNED_LEF_RESIDUALS` by name if the
  steered emit shifts `li.3`/`met1.2`.
- If skipped: `docs/results.md` names the pre-flip picorv32 golden
  state + the leg command.

## Step 3 — docs (one commit)

- `docs/status.md`: Last-updated entry (default-on + evidence
  pointers) + E6 table posture text.
- `docs/e6-drt.md`: steer/surcharge sections → default-on;
  cost-table row; closure-cost note "eligible" → "flipped".
- `docs/e6-negotiation.md`: header status + §3.4 outcome.
- `docs/results.md`: dated entry — flip, M1–M3 (+M4/M5 if run)
  numbers, JS/JO + CS/CO evidence cited, jpeg `--max-iters 2`
  limitation named.

## Step 4 — close-out

- Final `cargo test --workspace --profile verify` +
  `cargo clippy --workspace --all-targets -- -D warnings` green.
- Commit audit (explicit paths, no `git add -A`), `kurena show`
  card prep, hand to review.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `Default` flip + doc
- `crates/grus-eda/src/main.rs` — flag pair, literal, help, parse test
- `crates/grus-eda-core/tests/drt.rs` — pins per `tests.md`
- `Cargo.toml`, `Cargo.lock` — `0.18.0`
- `tests/designs/gcd/` — extracts + regenerated goldens
- `tests/designs/picorv32/` — optional extracts/golden
- `docs/status.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/results.md`
- `kurena/tasks/drt-wave-steer-default/design/` — this file set
