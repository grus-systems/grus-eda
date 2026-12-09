# drt-met1-hull-penalty — steps

Ordered work packages. The Phase-A patch is working-tree-only
through WP4; commits start at WP5 (docs/measurement-only) or WP6
(ship path). Nothing under `crates/` is committed unless Phase B
ships.

## WP0 — artifact bootstrap + baseline pinning (no commit)

- Copy/sha-verify ours picorv32 DEF from sibling worktree
  (`cc96fe38a035446d`, 5,380,125 B); sha-verify oroute DEF if
  needed for context.
- `grus-eda drc --json` on committed picorv32 + gcd DEFs → pin
  per-rule findings + antenna (expected picorv32 {met1.2:3,
  met3.6:1}/119, gcd zeros).
- `met1_underuse_census.py --single-def` on both committed DEFs →
  confirm decision.md §2 anchors.
- `git status` clean except `kurena/tasks/drt-met1-hull-penalty/`.

## WP1 — Phase-A patch + inertness proof (no commit)

- Implement legs.md L1 (graph.rs + maze.rs + main.rs).
- `cargo build --release -p grus-eda`;
  `cargo test --workspace --profile verify` + clippy `-D warnings`
  green.
- Capture patch diff → run-record.
- gcd `masked` sanity emit → `cmp` vs `gcd.drt.ours.routed.def`
  (probes.md §2.4). Mismatch → stop, diagnose.

## WP2 — masked controls (no commit)

- picorv32 `masked` ×1 → `cmp` vs sha-verified sibling DEF.
- aes `masked` ×2 → self-`cmp` + anchors vs decision.md §2.
- Census + `drc --json` each; record rows.

## WP3 — open arm (no commit)

- `open` (k=0) ×2 on gcd + aes + picorv32, detached for picorv32.
- Corroboration check vs predecessor unmask numbers
  (decision.md §4): picorv32 ≈ unrouted 2,111 / met1 share 0.175.
  Large deviation → investigate site discrepancy before priced
  arms; record.

## WP4 — priced sweep (no commit)

- `p8`, `p32`, `p128` ×2 on all three designs (picorv32 detached).
- After each triggering arm's rows land, evaluate the decision.md
  §4 extension rules independently: `p512` iff `p128` shows
  ≥2.0 pp share gain AND unrouted breach; `p4` iff `p8` shows
  <2.0 pp share gain AND unrouted ≤ 1,814. Each fires at most
  once.
- Complete arm table → verdict per decision.md §4.

## WP5 — measurement-only landing (commit 1: `docs:`) — only if not shipped

- run-record.md complete: patch diff verbatim, arm table, verdict
  computation, runtimes, ran-vs-pending, revert evidence.
- `docs/results.md` dated entry; `docs/e6-drt.md` follow-up note
  (which penalty outcomes were tested); `docs/status.md` line.
- Revert patch (`git checkout -- crates/`), rebuild, gcd masked
  emit `cmp`-verify, `git status` clean for `crates/`.
- Commit docs + design docs only.

## WP6 — ship path (conditional; commits per phase-b.md §3)

- Only on `shipped`: posture collapse + version bump + regenerate
  picorv32 goldens via `generate_drt_ours.sh` + `check_drt_ours.sh`
  verify lanes + prove-red + docs — functional commit(s) per
  phase-b.md §3.

## Stop conditions (any → halt, record, surface)

- sha/anchor mismatch; masked-control inertness failure; census
  `unrouted_count` ≠ emit-log `unrouted`; probe patch accidentally
  staged; test/clippy red on the patched tree; detached budget
  exceeded (record unrun legs `pending` with repro commands —
  verdict only if ≥3 priced magnitudes landed on picorv32).
