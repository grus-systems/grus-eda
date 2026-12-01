# steps — ordered plan (post-checkpoint)

**Superseded scope:** original Steps 0–3 (instrumentation, profile
legs, fix selection + implementation) are complete inside
`fd108d0 kurena: wip checkpoint` — see `resume.md` §1–2 for the
verified inventory and leg table. This file is the plan for what
remains. Conventional Commits, English, explicit paths only
(never `git add -A`), agent trailer on every commit. Each step
fits one implement invocation (`timeout_sec=7200`); the long
picorv32 leg is detached and polled, never blocking.

## Step R0 — Preconditions (no commit)

- HEAD = `fd108d0` on `kurena/drt-res-hist-read-cost`; tree clean.
- `pico.s4fix` (PID 20575) still running → `/tmp/rescost/
  pico.s4fix.log`; take one `sample 60` for iter-3 attribution
  (`resume.md` §3). If it already exited, harvest the log/DEF.
- Confirm `tests/designs/picorv32/` artifacts seeded (they are —
  the legs used them).

## Step R1 — Version bump (`chore:`)

`Cargo.toml` `[workspace.package]` `0.17.1 → 0.17.2` (patch —
functional change landed in `fd108d0` without the AGENTS §5
bump). Commit message states it covers the res-hist read-cost
work; the bump could not ride the checkpoint retroactively.

## Step R2 — Verify suite (no commit unless red)

- `cargo test --workspace --profile verify` — the long pole.
- `cargo clippy --workspace --all-targets -- -D warnings`.
- On red: `fix:`/`test:` commits per failure, re-run (bounded by
  `max_verify_attempts = 3` — do not thrash).
- On green: proceed. `sta-regression` is not selected by this
  spec's `## Verify` — do not run it.

## Step R3 — Leg resolution + docs (`docs:`)

1. Resolve `pico.s4fix` per `resume.md` §3 (complete → harvest;
   iter-3 boundary → kill; hard cap elapsed 12 h → kill +
   partial counters). One `sample` if iter-3 still running.
2. `docs/results.md` **entry 2** (`docs.md` spec):
   - post-fix table — `gcd.s0fix`/`gcd.s4fix`/`pico.s0fix`/
     `pico.s4fix` with `route_ms`, unrouted census, `iter_prov`
     tail, peak RSS vs the step-0 leg;
   - DEF identity proofs (sha256s in `resume.md` §2 — step-0
     golden equality + step-4 pre/post-fix equality);
   - counter deltas proving the read-side reduction;
   - gate outcome per `decision.md` — expected honest negative
     (bound exceeded; `close_self_spacing` residual named);
   - correct entry 1's stale "Leg B continues" line (killed
     mid-iter-2);
   - "not run" notes: no Leg D sweep (cost model unchanged —
     R2b/R1 are output-invariant), Leg E determinism spot-check
     skipped with reason (per-attempt memo + `&ResHist`-frozen
     store; `test_rayon_route_determinism` covers it).
3. `docs/e6-negotiation.md` §2/§6 — no knobs moved; add only a
   pointer sentence if the text still describes the old
   `HashMap` read path.
4. `docs/e6-drt.md` §7 — res-hist paragraph: `cells_nonzero`
   nonzero enumeration + per-attempt `edge_cost` memo; posture
   `RES_HIST_STEP_DEFAULT = 0`.
5. `docs/status.md` — res-hist residual line per `docs.md`.
6. One `docs:` commit, explicit paths.

## Step R4 — Gate + re-card

- Gate per `decision.md` §1: bound met + evidence good →
  decision card with the data table (flip is the user's call);
  else `RES_HIST_STEP_DEFAULT = 0` stands, reason + numbers in
  results.md. Expected: negative — say so with the condition
  that failed.
- Doc-only diffs after R2 need no suite re-run — state that.
- `kurena show drt-res-hist-read-cost` for the record.

## Files

- `Cargo.toml`
- `docs/results.md`
- `docs/e6-negotiation.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `crates/grus-eda-core/src/drt/maze.rs` (only if R2 goes red)
- `kurena/tasks/drt-res-hist-read-cost/`
