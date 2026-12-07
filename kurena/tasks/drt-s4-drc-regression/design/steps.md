# steps — work packages, commands, commit plan

Serial throughout — `route_ms`/wall comparisons and the
single ~30 min aes leg do not tolerate concurrency
(`drt-blocker-ext-w4` contention precedent). Long legs in
the main checkout `runs/` only (spec); the probe test itself
runs in the worktree (legs.md §artifact handling).

## WP0 — prep (main checkout)

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
git status --porcelain            # expect clean, on dev
git log --oneline -3              # record HEAD for the entry
cargo build --release -p grus-eda
PDK=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
TLEF=$PDK/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$PDK/lef/sky130_fd_sc_hd.lef
ls "$TLEF" "$LEF"
ls tests/designs/aes/runs/drt-s4-posture-eval/   # expect the 8 eval files
mkdir -p tests/designs/{aes,picorv32,gcd,jpeg}/runs/drt-s4-drc-regression
```

Spot-check eval artifact integrity: `shasum -a 256` the two
aes DEFs; compare prefixes against whatever the eval's
results.md entry recorded — record actuals in the WP1 entry
(do not assume; if no recorded hash exists, this run's hash
becomes the reference and the DEF-sha gate compares
probe-leg output to *this* file).

## WP1 — freshness DRC re-run (A0) (~2 min)

```sh
for leg in default s4; do
  target/release/grus-eda drc --tlef "$TLEF" --lef "$LEF" \
    --def tests/designs/aes/runs/drt-s4-posture-eval/aes.$leg.def \
    --json tests/designs/aes/runs/drt-s4-drc-regression/aes.$leg.drc.json \
    2>&1 | tee tests/designs/aes/runs/drt-s4-drc-regression/aes.$leg.drc.log
done
```

Assert finding-set equality vs `runs/drt-s4-posture-eval/
aes.{default,s4}.drc.json` (the diff script's identity key —
run it in a `--check-only` mode or a 5-line jq/python
compare). Delta ⇒ stop, name it (DRC drift is itself a
finding). Use the fresh JSONs as diff inputs.

## WP2 — diff script + aes artifact diff (A1) (~10 min)

Write `tests/designs/drc_posture_diff.py` per analysis.md.
Run on aes (fresh JSONs + eval logs/DEFs + no EO file yet —
`ext_window` tags report as `pending`). Self-checks must
pass: DEF via/wirelength totals vs log census, parsed net
count vs `routed=`.

Commit 1: `test: add posture DRC diff script` — script +
`tests/designs/aes/aes.drc.s4-drc-regression.diff.log`
extract (interim verdict clearly marked `ext_window:
pending probe leg`).

## WP3 — aes s4 probe leg ×2 (A2) (~1–1.2 h serial)

Add `AES_S4_LEG` + `test_drc_regression_probe_aes_s4` per
legs.md. Build test binary in worktree:

```sh
cargo test --release -p grus-eda-core --test drt \
  test_drc_regression_probe_aes_s4 -- --ignored --nocapture \
  2>&1 | tee tests/designs/aes/runs/drt-s4-drc-regression/aes.s4leg.run1.log
# run2 identical → aes.s4leg.run2.log
cmp <(grep -o 'route_digest.*' run1) <(grep -o 'route_digest.*' run2)
shasum -a 256 tests/designs/aes/runs/drt-s4-drc-regression/aes.s4.def
```

Copy DEF+logs to main-checkout `runs/drt-s4-drc-regression/`
(worktree `runs/` does not survive). Extract committed
`.log`s. Compare DEF sha256 vs eval `aes.s4.def` → pick the
`ext_window` vs `ext_window_proxy` path (legs.md §gate).

If DEF matches: run `grus-eda drc --json` on the probe DEF —
optional sanity (should reproduce eval s4 findings; a delta
is a determinism/emit finding, investigate).

Commit 2: `test: add aes s4 DRC-regression probe leg` —
`tests/drt.rs` changes + committed extracts.

## WP4 — verdict (A3) (~10 min)

Re-run `drc_posture_diff.py` with the `EO|` file → final tag
multiset, primary classes, antenna deltas, hypothesis
mapping. Run the picorv32/gcd corroboration diffs if they
discriminate (free). Record verdict + jpeg cost statement in
`docs/results.md` (dated entry, verbatim numbers from
extracts). jpeg artifact diff ONLY if mechanism transfers
(overview §5); jpeg route leg per legs.md cost — default no.

Gate check vs decision.md: mechanism-attributable + bounded
fix + matrix passable ⇒ WP5; else WP6 with named residual.

Commit 3: `docs: record s4 DRC-regression attribution` —
results.md (+ e6-drc/e6-negotiation/status lines).

## WP5 — Phase B (conditional)

Per decision.md: one bounded fix in `src/drt/*`/`src/*`,
non-regression matrix legs (legs.md §Phase-B: gcd.s4 +
picorv32.s4 probe legs ×2 processes, aes.s4 re-run, DRC on
emitted DEFs, BothParties proof via pinned tests), version
patch bump in the same commit, results.md Phase-B entry.

Commit(s): `fix:`/`feat:` per conventional-commit rules +
trailer.

## WP6 — close-out

```sh
cargo test --workspace --profile verify
cargo clippy --workspace -- -D warnings
```

Docs sweep (status.md Last-updated, e6-* residuals), final
commit `docs:`/`chore:` as appropriate. If Phase B shipped,
re-verify the matrix numbers quoted in results.md against
the committed extracts before committing.

## Failure protocol

- Eval artifact missing/corrupt → check main checkout
  `runs/drt-s4-posture-eval/` first; if truly gone, the spec
  fallback is re-routing — escalate via kurena card before
  spending hours.
- DRC finding-set drift (WP1) → stop; DRC code changed since
  eval — name it, re-baseline or escalate.
- Probe DEF sha mismatch → expected post-B1 possibility;
  follow legs.md §gate, do not treat as failure.
- Probe leg nondeterminism (run1≠run2 digest) → determinism
  bug; stop and root-cause before any Phase-B decision.
- Any leg diverging from pre-registered anchors → record
  actuals, name the divergence in results.md; anchors are
  stop-and-investigate signals, not auto-failures unless the
  spec says so.

## Files

- `tests/designs/drc_posture_diff.py` (new)
- `crates/grus-eda-core/tests/drt.rs` (probe leg + pins)
- `tests/designs/*/*.drc.s4-drc-regression.*.log`,
  `*.drt.s4-drc-regression.*.log` (committed extracts)
- `docs/results.md`, `docs/e6-drc.md`,
  `docs/e6-negotiation.md`, `docs/status.md`
- `crates/grus-eda-core/src/drt/*`, `crates/grus-eda/src/*`,
  `Cargo.toml` — Phase B only
- `kurena/tasks/drt-s4-drc-regression/design/` — this set
