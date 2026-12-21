# cts-latency-preserve — Commit sequence

Two possible endings, decided by `decision.md` after Phase B. In both
cases the experiment evidence and the outcome land in **one** commit —
the acceptance requires the before/after evidence "in the same commit
where behavior changed", and for the negative branch the evidence *is*
the change.

## Branch N — negative result (no dominating configuration)

### Commit — `docs:` Record CTS insertion-latency/drive-strength tradeoff measurement

- `docs/e5-cts.md` — the intrinsic-tradeoff record per
  `decision.md`'s negative-result contents (§2.5 addendum or §5 bullet;
  keep §2.5's shipped-rule description accurate — it still describes
  v0.18.27 correctly).
- `docs/results/2026-12.md` — dated entry: Phase-A separability
  tables, the full per-(leg, design) experiment table (stdev, slope,
  lat_min/lat_max, spread, wcs, inserted count, buffer mix), Q1
  per-level attribution, Q2 threshold/wirelength scan evidence,
  iteration record, determinism notes, runtimes, not-run list,
  verify-lane summary.
- `docs/results.md` — month count (`rg -c "^#{2,3} 2026-"
  docs/results/2026-12.md`) + latest-entry line, same commit.
- `docs/status.md` — E5 row / follow-up #4 updated with the measured
  tradeoff (the level-shift residual now has its latency-cost
  explanation on record).
- **No** `tree.rs`/`mod.rs`/`Cargo.toml`/golden changes — scratch
  instrumentation and const edits fully reverted; `git status` shows
  only the doc paths. No version bump (no functional change).

## Branch P — production change (dominating configuration found)

### Commit — `feat:` <short rule description>

(`0.18.27 → 0.18.28` patch — behavioral refinement, 0.x rule)

- `crates/grus-eda-core/src/cts/tree.rs` — the adopted rule per
  `decision.md` Shape T or Shape W; all Phase-A/B scratch instrumentation
  removed (`CTS_GROUP`/`CTS_FEAT` `eprintln!`s gone — verify by grep).
- `crates/grus-eda-core/src/cts/mod.rs` — new unit tests per
  `tests.md`; `CtsTol`/`PICORV32_CTS*` re-pins only where re-measured
  values improve or hold, comments citing the results entry.
- `Cargo.toml` — `[workspace.package] version` → `0.18.28`.
- `tests/designs/gcd/gcd.cts.ours.{def,report.json}` +
  `tests/designs/README.md` row — regenerated **iff** `git diff` after
  `generate_cts_ours.sh gcd` shows a change; justified by the
  before/after numbers in the same commit.
- `docs/e5-cts.md` — §2.5 rewritten to the shipped rule (or amended
  with the level/gate dimension), §2.8/§2.9/§2.10 cross-checks, §5/§6
  updates per `docs.md`.
- `docs/results/2026-12.md` + `docs/results.md` — the same evidence
  entry as Branch N **plus** the adopted-config before/after verdict
  against every acceptance criterion.
- `docs/status.md` — E5 row / follow-up #4.

### Gate before committing (both branches)

- Phase A dump analyzed; Phase B table complete for every leg that was
  run; skipped legs named with reason.
- V0 reproduced the recorded v0.18.27 numbers (or the divergence is
  itself recorded as a finding).
- Dominance decision made per `decision.md` and stated explicitly —
  adopted config named, or negative result declared.
- `git status` shows only intended paths: no `runs/` artifacts, no
  census JSONs, no `.kurena/` edits, no leftover scratch code
  (`rg "CTS_GROUP|CTS_FEAT|INFINITY" crates/` clean where expected).
- Verify lanes green: `cargo test --workspace --profile verify`,
  `cargo clippy --workspace --all-targets -- -D warnings`.
- Fail-proof record for any new mechanism (tests.md), performed and
  restored, noted in the results entry.
