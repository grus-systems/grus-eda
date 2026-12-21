# cts-drive-strength — Commit sequence

One commit. The acceptance requires golden regeneration and the
before/after evidence "in the same commit where behavior changed" —
splitting code from its justification would violate that, so code,
tests, version bump, goldens, and docs land together.

## Commit — `feat:` Wire-aware interior CTS drive-strength selection

(`0.18.26 → 0.18.27` patch — behavioral fix, 0.x rule)

### Code

- `crates/grus-eda-core/src/cts/tree.rs`
  - `const WIRE_UPGRADE_TAU_NS` + doc (calibrated value, cites the
    results entry).
  - `pub(super) fn group_wire_tau_ns` — pure severity helper per
    `rule.md`.
  - `pick_buffer` → `pub(super)`, returns `MacroId`, gains
    `root_buf: &str` + `rc: WireRc` params; severity gate +
    dedup'd `[root_buf] ++ buf_list` candidacy; `c_est` unchanged.
  - `run_cts`: keep whole `WireRc` (drop `.c_pf_per_um` projection),
    pass `&cfg.root_buf` + `wire_rc`; use returned `MacroId`
    directly; delete `tree_macros` slice + `position()` lookup;
    validation loop unchanged.
- `crates/grus-eda-core/src/cts/mod.rs`
  - `CtsConfig::buf_list`/`root_buf` doc comments: note `root_buf`
    is also the interior upgrade member when wire severity clears
    the threshold.
  - Module doc §-references if they describe sizing (check the
    top-of-file contract paragraph).
- `Cargo.toml` — `[workspace.package] version` → `0.18.27`.

### Tests (same commit)

- `cts/mod.rs` `#[cfg(test)]`: the `group_wire_tau_ns` and
  `pick_buffer` tests from `tests.md`; census assertion only if the
  calibrated picorv32 outcome is stable and meaningful.
- Floor re-pins (`CtsTol`, `PICORV32_CTS_SKEW_ABS_NS`) only where
  re-measured values improve/hold — never loosen; comments cite the
  results entry.

### Goldens (same commit, iff changed)

- `tests/designs/gcd/gcd.cts.ours.def` +
  `gcd.cts.ours.report.json` via `generate_cts_ours.sh gcd` —
  expected unchanged (tiny segments); if `git diff` shows a change,
  keep it and justify via the before/after numbers.
- `tests/designs/README.md` `gcd.cts.ours.def` row — update counts
  iff regenerated.
- picorv32 ours artifacts regenerated locally (gitignored — drift
  freshness only, not committed).

### Docs (same commit)

- `docs/e5-cts.md` — per `docs.md` checklist (§2.5 rewrite is the
  substantive change).
- `docs/results/2026-12.md` — the dated before/after + calibration
  entry; `docs/results.md` — month count + latest-entry list.
- `docs/status.md` — E5 row / follow-up #4 only if the measured
  outcome changes the verdict or the named residual.

### Gate before committing

- Calibration histogram recorded; `WIRE_UPGRADE_TAU_NS` chosen and
  justified.
- Both probe harnesses run post-change (all phases except `census`);
  comparison.json metrics extracted; acceptance criteria evaluated
  and stated explicitly (jpeg improvement, picorv32 non-regression,
  cost guardrails).
- Determinism: two `grus-eda cts` runs → identical SHA-256.
- Fail-proof breaks performed and restored (tests.md).
- `cargo test --workspace --profile verify` green;
  `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `git status` shows only the listed paths — no `runs/` artifacts,
  no census JSONs, no `.kurena/` edits.

## If measurement says the rule doesn't help

Do not ship a threshold that fails the pre-registered criteria
silently. Options in order: (a) iterate the threshold lower within
the calibrated band and re-probe; (b) if the whole severity-gated
upgrade direction proves inert on jpeg, land the commit as
`feat:` + honest named residual in the results entry (the mechanism
is then disproven, which is itself the ticket's evidence) — but only
after the iteration record shows the attempts. Never tune until the
numbers pass without recording the failed legs.
