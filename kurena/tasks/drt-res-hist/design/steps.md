# steps — post-card implementation

Ordered plan for the decided work: dev-merge → quantum fix →
posture-B flip → step-0 re-capture → docs → verify → re-card.
Each step is one logical commit (the merge commit excepted — it is
its own commit by construction). Conventional Commits, English,
explicit paths only (never `git add -A`), agent trailer on every
commit.

## Step 0 — Preconditions

- HEAD contains `f4e596a` + the committed design docs; working tree
  clean except `kurena/tasks/drt-res-hist/design/`.
- `dev` = `013c6cd` (`drt-attach-probes` merged, v0.16.2).
- Do not reset, rebase, or `git add -A`.

## Step 1 — Merge dev

- `git merge dev` on `kurena/drt-res-hist`; resolve every conflict
  per `merge.md` — especially the `EdgeProbe::Rect` → `own_rect = r`
  demand rule and the tests/drt.rs pin targets (dev's values).
- Complete the merge commit; message names the semantic resolutions
  (Rect-arm demand coverage, pin targets = dev baseline).
- Smoke: `cargo check --workspace`, then
  `cargo test --profile verify -p grus-eda-core --lib` (maze.rs unit
  pins, both sides' new tests). Do not run `tests/drt.rs` route legs
  yet — pins are step-0 targets but the default is still step 4.

## Step 2 — Per-axis quantum (review medium)

Per `model.md` §2 and `decision.md` §5:

- `ResHist::new`: `quantum: Vec<i32>` → `Vec<[i32; 2]>` — per-axis
  min positive diff of `tracks_x[l]` / `tracks_y[l]` separately
  (no merge), per-axis tech-pitch fallback, floor 1.
- `cells`: pick `self.quantum[l][x_axis as usize]` — `x_axis =
  true` (vertical lines, along-line y) uses the tracks_y-derived
  entry; `x_axis = false` uses tracks_x.
- Doc text: `model.md` §2 rewrite, `api.md` §1/§4 field doc,
  `maze.rs` field doc.
- Optional: one small unit pin with split-pitch fixture tracks
  asserting per-axis quanta — add only if it stays small.
- **Escape**: if the change grows beyond `ResHist::new`/`cells`/
  docs/one pin, revert and record it as follow-up scope in
  `docs/results.md` with the medium's evidence — never silently.
- Commit: `fix:` or `refactor:` — it is a correctness-of-granularity
  fix for the opt-in path; step-0 output cannot move.

## Step 3 — Posture-B flip

Per `api.md` §1 and `decision.md` §1:

- `maze.rs`: add `pub const RES_HIST_STEP_DEFAULT: u32 = 0` with a
  doc naming the card decision and the picorv32 infeasibility;
  re-document `RES_HIST_STEP` as the K2 sweep pick (opt-in), not
  the default. `MazeConfig::default().res_hist_step =
  RES_HIST_STEP_DEFAULT`; field doc updated.
- `main.rs`: `--res-hist-step` `default_value_t =
  RES_HIST_STEP_DEFAULT`; help text names the K2 pick
  (`RES_HIST_STEP = 4`, `docs/results.md`).
- `tests/drt.rs`: `test_res_hist_step_divergence` docstring —
  "the production step" → the K2 pick / opt-in step; the comparison
  itself (explicit `RES_HIST_STEP` vs explicit `0`) already matches
  the contract. Add `assert_eq!(route_digest(&off),
  route_digest(&gcd_leg().route))` — pins that the shipped default
  *is* the step-0 baseline route.
- Unit pins unchanged: `ResHist::new(&tech, &tracks, RES_HIST_STEP)`
  keeps exercising the mechanism at step 4.
- Commit: `feat:` — ship-posture change (mechanism opt-in).

## Step 4 — Step-0 re-capture (prove by run)

On the merged, flipped tree, the shipped default must reproduce
dev@`013c6cd`'s baseline. Expected values (`tests.md` §5):

| artifact | expected | proof |
|---|---|---|
| `GCD_ROUTE_DIGEST` | `0xb5e6912dae8f0634` | `test_maze_census`/`test_unrouted_probe_gcd`/determinism legs green |
| probe literals | 80 nets / 93 pins; 53/36/4 | `test_unrouted_probe_gcd` green |
| `GCD_OCC_OFF_DIGEST` | `0xb774792adf87d13e` (expected to hold — Disabled never records collisions, so attach-probes cannot move it) | occupancy fail-proof test green; if red, investigate cause before re-pinning |
| `gcd.drt.ours.routed.def` | byte-identical to `git show dev:tests/designs/gcd/gcd.drt.ours.routed.def` | `generate_drt_ours.sh gcd` + `check_drt_ours.sh gcd`, then `git diff` |
| `gcd.drt.ours.reference.json` | regenerated; differs from dev's only in `grus_eda_version` (0.17.0), `route_ms`, and run metadata — `iter_*`/unrouted blocks must match dev's | inspect the regenerated file |
| `test_res_hist_step_divergence` | step-4 vs step-0 digests differ on the merged tree | test green |

Procedure:

1. `cargo build --release -p grus-eda`.
2. `tests/designs/generate_drt_ours.sh gcd` then
   `tests/designs/check_drt_ours.sh gcd`; `git diff` the routed DEF
   against dev's committed file — empty diff is the golden proof.
3. Focused verify-profile legs:
   `cargo test --profile verify -p grus-eda-core --test drt
   test_unrouted_probe_gcd`, `test_maze_census`,
   `test_res_hist_step_divergence`, `test_rayon_route_determinism`,
   and the occupancy fail-proof test — green against the dev-value
   pins is the digest/literal proof. A red pin is a real inertness
   bug: find the cause, never move the pin to match a leak.
4. picorv32: no leg re-run — reference.json already takes dev's at
   merge; literals identical on both branches and remain the
   v0.16.1 measurement (stale-but-labeled on dev too — attach-probes
   moved unrouted 1731 → 2137 without re-running the probe leg).

## Step 5 — Docs

Per `docs.md`:

- `docs/results.md`: append the ship-posture paragraph to the
  2026-11-30 entry — option B chosen, step-0 re-capture numbers
  (digest/literals/DEF-diff vs dev), §2.4 displacer named as
  follow-up scope, residuals carried (picorv32 legs infeasible,
  deferred literals now dev's versions), quantum disposition,
  post-merge opt-in caveat (step>0 numbers are pre-attach-probes
  evidence).
- `docs/e6-drt.md`: §7 paragraph + cost-table row — shipped default
  `0` (opt-in), `RES_HIST_STEP = 4` the K2 pick via
  `--res-hist-step`; formula/gating text unchanged.
- `docs/status.md`: merged "Last updated" header — v0.17.0
  drt-res-hist (opt-in posture) with v0.16.2 drt-attach-probes in
  the `Previous:` chain; E6 residual wording per `docs.md`.
- `docs/e6-negotiation.md`: unchanged (stays proposal).
- Commit: `docs:`.

## Step 6 — Verify trio

In `workflow.toml` order:

1. `cargo test --workspace --profile verify`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --release -p grus-eda-core sta` (`sta-regression`,
   `runner = "eda"` — needs the release build + LibreLane container;
   environment failure → capture the exact error and report, do not
   mark verified, do not silently skip)

`max_verify_attempts = 3` bounds the self-fix loop. Triage per
Step 4's rules: implementation bug → fix code; stale literal →
re-capture through committed scripts only; environment → report.

## Step 7 — Commit audit

Expected commits on the branch beyond `f4e596a`: the merge commit,
quantum, posture flip, re-capture (pins/goldens), docs. Version
stays `0.17.0` — the posture flip is inside the same unmerged
feature; the merge subsumes attach-probes' unreleased 0.16.2.

## Step 8 — Re-card

Present `kurena show drt-res-hist` output with: verify results, the
step-0 re-capture evidence (digest/literals/DEF diff vs dev), the
`docs/results.md` addendum pointer, and the named follow-ups
(§2.4 displacer, quantum-if-deferred, picorv32 opt-in viability).
No open questions remain — the card approves or rejects the
implemented posture.

## Files

Same superset as `overview.md` §Files.

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/probe.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `Cargo.lock`
- `crates/grus-eda/Cargo.toml`
- `docs/results.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `tests/designs/gcd/gcd.drt.ours.reference.json`
- `tests/designs/gcd/gcd.drt.ours.routed.def`
- `tests/designs/picorv32/picorv32.drt.ours.reference.json`
- `kurena/tasks/drt-res-hist/design/`
