# steps — ordered implementation plan

Each step is one logical unit of work; commits follow the kurena
pipeline convention (`kurena: implement drt-displacer-ripup` —
see `b08e6af`/`39e4065` for `drt-provisional-attach`), which may
batch adjacent steps into one commit. Stage explicit paths only —
never `git add -A`. Version bump rides the mechanism commit
(`docs.md` §7).

## Step 0 — Preconditions

- HEAD = `kurena/drt-displacer-ripup` worktree, clean except
  `kurena/tasks/drt-displacer-ripup/design/`.
- `cargo check --workspace` green on the untouched tree.
- Do not reset, rebase, or touch `dev`.

## Step 1 — Core mechanism (`RipupMode` + displacer bad-set)

Per `model.md`, `api.md` §1–§6:

- `maze.rs`: add `RipupMode` enum + `MazeConfig.ripup` field +
  `Default` arm.
- `maze.rs`: `record_hits -> bool` (saw flag in the foreign-match
  arm), `probe_collisions -> bool` (OR across the four arms).
- `maze.rs`: `displacers: BTreeSet<NetId>` per-iteration state;
  capture `probe_collisions` return at the commit callsite; insert
  `join.nets[i].0` on `true`.
- `maze.rs`: `bad` construction mode branch (`displacer` bool
  resolved once before the loop); both-parties loops verbatim in
  the else arm.
- `maze.rs` unit pins: the `route_prepared`-seam displacer-vs-
  both-parties fixture (`tests.md` §1) + `record_hits`/
  `probe_collisions` return pins (§2).
- `drt.rs`: add `RipupMode` to the `pub use maze::{...}` list.
- Commit (kurena convention): new opt-in rip-up mode. Version bump
  patch in `Cargo.toml` same commit; `Cargo.lock` via `cargo check`.

Smoke before commit: `cargo test --profile verify -p grus-eda-core
--lib` (maze.rs unit pins) + `cargo clippy --workspace --all-targets
-- -D warnings`.

## Step 2 — CLI + integration pins

Per `api.md` §7, `tests.md` §3–§5:

- `main.rs`: `RipupArg` ValueEnum, `DrtArgs.ripup` field, mapping,
  `MazeConfig` literal field, `cli_drt_parses` asserts.
- `tests/drt.rs`: `test_displacer_ripup_divergence` (§3a),
  `test_displacer_ripup_occ_disabled` (§3b), `test_ripup_res_hist_only_resolution`
  (§3c — route-folded into 3a if preferred), displacer arm of the
  rayon determinism pin (§5).
- Commit (kurena convention): CLI surface + integration pins.
  (Version already bumped in Step 1 — no second bump; this is the
  same feature. Prior tasks batched code+tests+docs into one
  `kurena: implement` commit — batching Steps 1+2 is acceptable.)

Smoke: `cargo test --profile verify -p grus-eda-core --test drt
test_displacer_ripup_divergence test_displacer_ripup_occ_disabled
test_ripup_res_hist_only_resolution` + the rayon pin + `cargo test
-p grus-eda --bin grus-eda cli_drt_parses` (or the main.rs test
target name).

## Step 3 — Measurement legs (no commit)

Per `measurement.md`:

1. `cargo build --release -p grus-eda`.
2. gcd legs (4) inline — `both-parties`/`displacer` × step0/step4.
3. picorv32 step-0 legs (2) detached; step-4 legs (2) attempted
   with timeout, infeasible recorded honestly.
4. Collect `iter_prov` vectors, unrouted census, `route_ms`,
   `post_route rss=` per leg.
5. `generate_drt_ours.sh gcd` + `check_drt_ours.sh gcd` for the
   committed-script baseline leg (E0 rule: reference values from
   committed scripts).

No commit — measurements feed `docs/results.md` and the card.

## Step 4 — Docs + results entry

Per `docs.md`:

- `docs/results.md`: dated entry with the A/B tables, commit-order-
  bias and stranded-victim verdicts, ship-posture recommendation,
  exact argv, what ran vs untested.
- `docs/e6-negotiation.md` §2.4/§3.3: landed semantics + posture +
  pointer to results.
- `docs/e6-drt.md` §7/§8: `RipupMode`, `--ripup-mode`, bad-set
  description.
- `docs/status.md`: only if the card flipped a default posture.
- Commit (kurena convention): results + mechanism docs — prior
  tasks folded `docs/results.md`/`status.md`/reference-JSON regen
  into the `kurena: implement` commit itself. If the card approved
  a posture flip, that flip rides the same commit with the digest
  re-pin via committed scripts.

## Step 5 — Full verify

`workflow.toml` gate:

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both green before re-card. `timeout_sec = 7200` covers the suite.

## Step 6 — Re-card

Present `kurena show drt-displacer-ripup` + the `docs/results.md`
entry + `decision.md`'s posture recommendation. The card picks the
ship posture; if it flips a default, that is Step 4's conditional
commit, then re-verify.

## Files touched per step

| step | files |
|---|---|
| 1 | `maze.rs`, `drt.rs`, `Cargo.toml`, `Cargo.lock` |
| 2 | `main.rs`, `tests/drt.rs` |
| 3 | (none — measurements) |
| 4 | `docs/results.md`, `docs/e6-negotiation.md`, `docs/e6-drt.md`, `docs/status.md` (cond.) |
| 5 | (none — verify) |

## Files

- `kurena/tasks/drt-displacer-ripup/design/steps.md` (this file)
- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `Cargo.toml`, `Cargo.lock`
- `docs/results.md`, `docs/e6-negotiation.md`, `docs/e6-drt.md`, `docs/status.md`
