# steps — implementation order, commits, re-card

Ordered plan. Each numbered item is one logical commit
(Conventional Commits, English, explicit paths only — never
`git add -A`, agent trailer on every commit). Legs are detached
and committed incrementally per `measurement.md` §3 — a driver
timeout loses at most the in-flight leg.

## Step 0 — Preconditions

- HEAD contains these design docs; tree clean except
  `kurena/tasks/drt-wave-steer-picorv32/design/`.
- `dev` merge base; no rebase/reset. `git worktree` already in
  place (`.kurena/wt/drt-wave-steer-picorv32`).
- Preserve while `wave_steer`/`attach_block_price` are at shipped
  values: `GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`, gcd probe
  literals (80/93; 53/36/4), picorv32 literals (2,137/3,489;
  1539/1312/466/73/51/48).
- `tests/designs/picorv32/picorv32.placed.def` present
  (`generate_ref.sh` if absent — gitignored input).

## Step 1 — Knob plumbing (`feat:` + version bump)

Per `api.md` §1:

1. `MazeConfig.attach_block_price` (default `ATTACH_BLOCK_PRICE`)
   + `attach_offer`/`route_one_net`/`extend_once` param threading +
   `route_prepared` call sites.
2. `probe_unrouted`/`probe_net` trailing param + call sites.
3. `main.rs` `--attach-block-price` flag + `MazeConfig` literal.
4. `Cargo.toml` workspace `0.17.2 → 0.17.3` (patch — backward-
   compatible feature; `Cargo.lock` regenerates).
5. `cargo check --workspace` + `cargo clippy --workspace
   --all-targets -- -D warnings` clean.

**Inertness gate**: at shipped values every route/probe output is
byte-identical — run `cargo test --profile verify -p grus-eda-core
--test drt` fast legs; any literal/digest movement is a bug.

## Step 2 — Test infrastructure (`test:`)

Per `api.md` §2 + `tests.md` §1–§2:

1. `shared_leg_cfg` refactor; `GCD_STEER_LEG`/`PICORV32_STEER_LEG`
   + `steer_leg_for`.
2. `maze_census_steer` → shared leg (+ per-net unrouted block).
3. `test_unrouted_probe_gcd_steer` → shared leg + crosstab.
4. New `test_unrouted_probe_picorv32_steer`.
5. Inertness/passthrough pins (`tests.md` §2).
6. Verify-profile drt legs green (the shared-leg refactor must not
   move any pinned value — steered legs are all `#[ignore]`d).

## Step 3 — Leg G: gcd steer smoke

`measurement.md` §2 Leg G — one process, both steer tests. Confirms
the shared leg + probe mirror before picorv32 hours. Commit log
extract + results.md subsection if it reveals anything the recorded
gcd entry didn't (else note "reproduced" in the ON entry).

## Step 4 — Leg ON: picorv32 steered (detached, the long pole)

Launch per `measurement.md` §2/§3 **immediately after Step 3** —
do not wait for OFF. Poll the log (`drt: mem iter=` /
`drt: attach iter=` / `drt:   net[…]` lines show live progress).
On completion: filtered log →
`tests/designs/picorv32/picorv32.drt.wave-steer.on.log`, dated
`docs/results.md` subsection, commit. Then Leg OFF.

If the 48 h bound hits mid-hard-iteration: kill, record partial
iter progress in results.md, commit the partial record, and take
the `decision.md` §3 fallback branch.

## Step 5 — Leg OFF: picorv32 control (detached)

After ON completes (sequential — never concurrent). Same commit
pattern. Literal-match statement required in the entry.

## Step 6 — Conditional: sweep (Legs S → pick → C)

Only if Leg ON shows census signal (`measurement.md` §4/§5):

1. gcd CLI sweep at `{4096, 16384, 65536, 1048576}` — sequential,
   ~10–20 min each; commit the sweep table subsection when done.
2. Pick `B*` per `measurement.md` §7.
3. If `B* ≠ 65536` and picorv32 confirmation is warranted: add the
   `GRUS_DRT_BLOCK_PRICE` sweep leg (`api.md` §3, `tests.md` §3 —
   separate `test:` commit if the env approach is accepted) and
   run Leg C detached; commit on completion.

If ON shows no signal: skip Steps 6 entirely, record "sweep not
run — no signal" in results.md and `decision.md` §4.

## Step 7 — Posture + docs

1. Fill `design/decision.md` §4 (posture, A/B summary, `B*`,
   evidence pointers).
2. `docs/e6-negotiation.md` §3.4 measured-outcome update;
   `docs/e6-drt.md` constants-table row + steering paragraph;
   `docs/status.md` Last-updated prepend.
3. Commit docs.

## Step 8 — Verify trio (`workflow.toml` order)

1. `cargo test --workspace --profile verify`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --release -p grus-eda-core sta` (needs release
   build + LibreLane container; environment failure → report
   exactly, do not mark verified)

`max_verify_attempts = 3` bounds the self-fix loop. Note: verify
must run AFTER all legs — it re-runs the fast suite only; the
`#[ignore]`d measurement legs are not part of it.

## Step 9 — Commit audit + re-card

Expected commits: design docs (already committed by pipeline),
`feat:` knob plumbing + bump, `test:` leg infrastructure,
per-leg artifact commits (G/ON/OFF/S/C as applicable), docs,
any verify fixes. Present `kurena show drt-wave-steer-picorv32`
with: verify results, A/B tables, sweep pick, posture vs
`decision.md` §1, named residuals (ON-leg bound outcome if
applicable, determinism scope = gcd-only, res_hist×steer caveat,
probe-at-B* coverage).
