# steps — ordered work packages and commit plan

Phase A is measurement-only; Phase B is conditional on
decision.md §1/§3. Commands run from the worktree root
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/drt-antenna-attrib`).
`RUN` = `tests/designs/picorv32/runs/drt-antenna-attrib`;
`E7WT` = the e7-antenna-refresh sibling worktree (probes.md);
`PDK_ROOT` default `~/.ciel`.

## WP0 — pre-flight + artifact bootstrap (no commit)

Per probes.md: verify `picorv32.routed.def` sha256_16 ==
`9f5bf14bee45454a` (== `picorv32.drc.reference.json` input);
verify + copy the sibling ours DEF (sha256 must ==
`cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8`,
5,380,125 B) and its `runs/drt-ours/` artifacts into `$RUN/sibling/`.
Mismatch → emit fallback (`generate_drt_ours.sh picorv32`
detached ~12 min, then `check_drt_ours.sh picorv32`); sha still
differing → stop (route drift). Verify decomposition inputs
(`picorv32.guide`, `picorv32.placed.def`, both reference
JSONs, TLEF/LEF). `cargo build --release -p grus-eda`; docker +
pinned image reachable.

## WP1 — probe script + legs ×2 (commit C1: script)

1. Write `tests/designs/antenna_probe.sh` per measurement.md §2
   — self-reinvoking container script in the
   `check_drt_ours.sh` step-A idiom (read tlef+lef+def,
   `DRC-ANT-READDEF-OK`, command-surface probes,
   `check_antennas -verbose` with bare fallback, `DRC-ANT-RESULT`
   markers; no write_def/Magic).
2. gcd smoke: `antenna_probe.sh tests/designs/gcd/gcd.routed.def`
   → expect `Found 0 net violations`.
3. Legs of record per measurement.md §2 + probes.md naming:
   `antenna.{ours,or}.run{1,2}.log`,
   `grus_drc.{ours,or}.run{1,2}.{json,log}`, each ×2;
   `cmp` pairs per the cmp-clean protocol (JSON `runtime_ms`
   stripped before compare; transcript banners filtered and
   the filter recorded).
4. Cross-validate fresh logs vs `$RUN/sibling/` copies and the
   on-disk `runs/drc/antenna.log` (probes.md).
5. L6 gcd `grus-eda drc` control on both committed gcd DEFs.
6. Record runtimes (wall per leg + `runtime_ms.antenna`).

## WP2 — decomposition tool + tables (commit C2: script)

1. Write `tests/designs/antenna_decompose.py` per
   decomposition.md — verbose-log parser, DEF parser,
   guide/LEF joins, T1–T8 emitter, T8 = the decision.md §1
   classifier implemented deterministically.
2. Prove it can fail (AGENTS lesson 7): feed the oroute log
   as `--ours-log` once → integrity anchors must abort;
   restore.
3. Run ×2 → `cmp` `decomp.run{1,2}.json` + `.md`.
4. Paste the `--md` tables into `design/run-record.md` (the
   committed record — decision.md's Files list names
   run-record.md, not a separate decomp file).

## WP3 — verdict (in run-record.md; commit C3)

1. Read T8 class counts from `decomp.run1.json`; apply
   decision.md §1: dominant = one class ≥60/119 nets, else
   `diffuse`.
2. Write the four hypothesis verdict lines per decision.md §2
   (each with numbers, including the explicit diode answer).
3. **Gate**: `mechanism-named:<class>` → WP4; else → WP5
   measurement-only.

## WP4 — Phase B (conditional; commit C4)

Only on `mechanism-named` AND a bounded candidate surviving
phase-b.md's disqualifiers (decision.md §3: bounded site,
~50–150 lines, deterministic, prove-red). Sequence per
phase-b.md "Phase B probe legs": implement →
`generate_drt_ours.sh picorv32` detached → `check_drt_ours.sh
picorv32` (committed JSON regenerated — expected diff only)
→ probe legs ×2 on the new DEF → per-net join exact →
non-violating-net DEF diff clean → prove-red → version bump in
the same commit → full gate. Any invariant breach → revert,
record the failed arm in run-record.md, land measurement-only.

## WP5 — docs + gate (commit C5)

Per docs.md: `docs/results.md` dated entry (ours vs OpenROAD
numbers, T1–T8 headline shares, runtimes, verdict, Phase-B
outcome), `docs/e7-drc.md` §20 "Gate posture and residuals",
`docs/status.md` E7 row + numbered item 4 + Last-updated
prepend; `design/run-record.md` completed (commands, wall
times, sha256s, verify arms, deviations). Then
`cargo test --workspace --profile verify` +
`cargo clippy --workspace --all-targets -- -D warnings`.

## Commit plan

| # | contents | trigger |
|---|---|---|
| C1 | `tests/designs/antenna_probe.sh` | WP1 script + gcd smoke green |
| C2 | `tests/designs/antenna_decompose.py` | WP2 tool + prove-red + cmp-clean runs |
| C3 | `design/run-record.md` (verdict + tables + hypothesis lines) | WP3 verdict recorded |
| C4 | Phase B diff (conditional) — `crates/` fix + version bump + regenerated goldens | only on `mechanism-named` + bounded fix |
| C5 | `docs/results.md`, `docs/e7-drc.md`, `docs/status.md` | all numbers final |

Measurement-only path = C1+C2+C3+C5 (no `crates/`, no version
bump, committed goldens untouched).

## Failure / stall protocol

- Emit fallback needed and picorv32 route exceeds window →
  ours-side legs pending with repro commands; land
  oroute-side tables + pending note; never fabricate.
- Probe `cmp` divergence → determinism finding; stop before
  committing tables.
- Decomposition integrity anchor fails (counts ≠ 119/236 or
  19/19) → DEF/checker drift finding; stop, record.
- Phase B invariant breach → revert to measurement-only;
  failed arm recorded in run-record.md.
- Permission-needed operations: none expected (no installs,
  no billable ops, no push) — batch any surprise into the
  final list.
