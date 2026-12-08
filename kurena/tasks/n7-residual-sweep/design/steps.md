# Steps — implementation order

## Phase A — census

1. **Confirm preregistration committed** — this doc set lands
   first; no measurement leg runs before it (acceptance gate).
2. **Build + environment check** — `cargo build -p grus-eda`;
   `ls` the fixture set (`picorv32.placed.def`,
   `tests/designs/gcd/power/gcd.vcd`, `gcd.rcx.spef`,
   `gcd.guide`, `gcd.guide.ours.spef`, microbench files); confirm
   container runs (`docker info` or the `mise exec` fallback).
3. **Item 1 — committed-data quantification** — join
   `trajectory.tsv` `s96` rows + `classification.md` k* table +
   golden + ours.tsv into the census rows (ours.tsv is the
   cap-512-era file — OR-side reference only, per `census.md`
   item 1; heredoc python,
   recorded verbatim in `docs/results.md` per the
   `n7-activity-golden` join precedent — or extend
   `select_activity_pins.py`-style committed script only if the
   join is reusable; default: heredoc). Run O-pico as the
   cap-96 cross-check/control. Then **Stage-1 trajectory
   observability** for the adaptive-cap evaluation; Stage-2
   ephemeral legs only if a rule survives.
4. **Items 2–3 — gcd legs** — O-gcd-{0,p,s,g} ×2 `cmp`; OR-2
   probes ×2; microbench test run (+ instrumentation §B printer
   if exact residuals needed); item-3 arithmetic check.
5. **Item 4** — census from committed golden only (no legs).
6. **Item 5 — mbwu fixture + legs** — write `mbwu.def`/`mbwu.sdc`/
   `mbwu.vcd` (spec: `census.md` item 5 + `mbw.*` as template;
   ungrounded dfxtp+inv cone drives `u_t/A`; VCD drops `a` and
   `u_t/A` vars); O-mbwu leg; OR-5 probe ×2; sanity gate; when-
   weight decomposition. Decide committed-vs-ephemeral for the
   fixture in `phase-b.md` §4b terms.
7. **Item 6 — OR-6 probes** — `prec_ud`, `prec_pud`, `prec_pi`,
   `prec_dup` ×2 each; compare against `activity.rs` recorded
   choices.
8. **Item 7** — census from committed golden only.
9. **Consistency gates** (`measurement.md` §5) — all `cmp`s,
   O-pico operating point, git-clean check.
10. **Census sign-off** — fill `census.md` measured columns +
    verdicts; write the Phase-A `docs/results.md` entry; update
    `docs/status.md` N7 row + `docs/roadmap.md` residual text.
11. **Phase-A landing check** — `git status` clean of `crates/`
    (unless Phase B entered); `cargo test --workspace
    --profile verify` + clippy green (`verification.md`).

## Phase B — at most one fix (conditional)

12. Selection per `preregistration.md` §3 → record in `census.md`.
13. Implement the bounded fix + test/golden updates.
14. Prove-red (`phase-b.md` §5) → restore → green.
15. Control legs: O-gcd-0-class leg, O-pico leg, E8
    `irdrop.rs` test — all gates in `phase-b.md` §3.
16. Version bump in the same commit; `docs/results.md` Phase-B
    entry; `docs/status.md`/`docs/roadmap.md` final residual
    text; `census.md` verdicts finalized.
17. Full gates (`verification.md`).

## Fallback — measurement-only

If no item is `bounded-fixable`, or the selected fix fails gates:
steps 10–11 land the census; skip 12–16 except the
`docs/results.md`/`docs/status.md`/`docs/roadmap.md` updates and
the ephemeral-fixture cleanup decision.

## Files

- `kurena/tasks/n7-residual-sweep/design/` — this document set.
- `tests/designs/microbench/mbwu.*` — conditional (step 6).
- `crates/`, `Cargo.toml`, `Cargo.lock` — Phase B only.
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md` — always.
