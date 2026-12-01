# sta-scale-bench — revision 2: review fixes

Context: the implementation already landed as `6951c06 kurena:
implement sta-scale-bench` (fixtures, measurement, results.md /
benchmarks.md entries, the `sta.prepare.clock.parity` scope, version
0.17.2). Human review **rejected** it; this revision is a fix-up on top
of the landed tree. **No fixture regeneration, no re-measurement, and
no `crates/` changes** unless verification demands it — every flagged
item is a file-location, shell-script, or docs-number fix.

## Review memo (verbatim)

> Medium: two raw logs (sta-scale-final-20261201-002952.log,
> sta-scale-s123-20261130-235904.log) are committed at the repo ROOT,
> outside declared scope — move them under docs/ or the fixture dir,
> or gitignore+untrack if they are pure run artifacts; do not leave
> stray files at root. Lows: fix generate.sh want arg unbound under
> set -u for the no-arg form and the silent-success invalid-size path;
> correct the +3-line count and untimed-residue figure in results.md.
> Re-verify and re-card.

## Verified facts (checked against the committed artifacts, 2026-12-01)

These were re-derived from the committed log, not assumed:

- **"+3-line" is wrong.** `git show 6951c06 --
  crates/grus-eda-core/src/sta/analysis.rs` is exactly **2 added
  lines** (`let t_cpar = …` + `drop(t_cpar);`). results.md must say
  "+2-line" (or drop the count).
- **Untimed-residue claim is half-wrong.** Recomputed per rep from
  `sta-scale-final-20261201-002952.log` as `wall − elapsed − loads`
  (≈ `wall − Σphases`: `elapsed=` tracks the non-load phases within
  a few ms — `elapsed ≈ Σphases − sta.load.*`, max deviation 3.4 ms
  at s4, phase-scope vs command-timer boundary):
  residue range **5.0–34.8 ms** — the "5–35 ms" absolute figure is
  correct. But "<1% of wall **at every size**" is false:

  | size | residue/wall per rep (%) | median residue (ms) |
  |---|---|---|
  | s1 | 2.3 – 9.5 | 19.9 |
  | s2 | 1.6 – 2.4 | 12.8 |
  | s3 | 0.3 – 1.5 | 9.8 |
  | s4 | 0.5 – 0.6 | 29.4 |

- **The `elapsed=586 ms` contention figure traces to no committed
  artifact.** Neither log contains it: s123 s3 elapsed ∈
  [1406.86, 2278.55] ms; final s3 elapsed ∈ [1408.0, 1974.0] ms. It
  was presumably an unlogged manual run. AGENTS verification
  discipline requires every results.md number to come from an
  executed, inspectable run → the contention paragraph must be
  rewritten using only the two committed logs (evidence below).
- **Logged cross-session evidence that *is* committable:** the s123
  log (~30 min earlier, same binary 0.17.2) shows s1 `elapsed=` as low
  as **17.58 ms** and `sta.eval.walk` spanning **0.52–17.96 ms**
  across reps, vs the matrix's s1 elapsed 175.7–398.0 ms and
  eval.walk 111.7–232.2 ms — small-size walls are contention-dominated
  by up to ~10×. s3 elapsed is ~unchanged across sessions (both
  contended): medians 1,918 vs 1,771 ms. Within-matrix spreads: s3
  wall 1.50–2.05 s (1.37×), s4 4.89–6.06 s (1.24×).
- The two logs total ~86 KB. Repo precedent commits run transcripts
  as evidence under `tests/designs/<d>/` (`*.openroad.txt`,
  `dcalc_*.txt`, `paths_*.txt`) — moving them into the latchscale
  fixture dir matches that convention and keeps the results.md entry
  auditable. Untracking was rejected as the primary fix because
  results.md cites the s123 session for the contention bound;
  deleting the evidence would orphan the claim.

## Fixes

### F1 — Relocate the two logs out of repo root (Medium)

```
git mv sta-scale-final-20261201-002952.log tests/designs/latchscale/
git mv sta-scale-s123-20261130-235904.log tests/designs/latchscale/
```

- Update the results.md citation (currently `log
  `sta-scale-final-20261201-002952.log``) to the new path
  `tests/designs/latchscale/sta-scale-final-20261201-002952.log`.
- Name the s123 log by full path in the rewritten contention
  paragraph (F4) so both sessions are traceable.
- **Prevent recurrence**: `kurena/tasks/sta-scale-bench/measure.sh`
  defaults `OUT` to a bare `sta-scale-<ts>.log` in the cwd (repo
  root) — that is how they landed there. Change the default to
  `tests/designs/latchscale/sta-scale-$(date +%Y%m%d-%H%M%S).log`
  (POSIX-sh safe; script already requires running from repo root)
  and update the usage comment. New logs then land next to the
  committed evidence, untracked until deliberately added — same
  lifecycle as other `tests/designs/` transcripts.
- Add `/sta-scale-*.log` (root-anchored) to `.gitignore` as cheap
  insurance against a future stray root log; it does not affect the
  tracked files under `tests/designs/latchscale/`.

### F2 — `generate.sh` argument handling (Low)

`tests/designs/latchscale/generate.sh` runs `set -euo pipefail` and
currently has `want="$1"` with no default → bare invocation dies with
`$1: unbound variable`; and an unknown size (`generate.sh s9`)
loops over `SIZES`, matches nothing, and exits 0 silently.

Fix, immediately before the `for spec in ${SIZES}` loop:

```bash
want="${1:-all}"
case "$want" in
    all|s1|s2|s3|s4) ;;
    *) echo "usage: $0 [s1|s2|s3|s4|all]" >&2; exit 2 ;;
esac
```

- `${1:-all}` preserves the documented optional-arg contract
  (`[s1|s2|s3|s4|all]` in the header comment) and cannot be unbound
  under `set -u`. Keep the `case` list in sync with `SIZES` if a
  size is ever added.
- The `case` validates **before** any `synth_size`/`docker run`
  call → invalid sizes fail fast with exit 2, and empty-ish typos
  (`s5`, `S1`, `--all`) are rejected. (`generate.sh ""` resolves to
  `all` via `:-`; acceptable.)
- Do **not** run bare `generate.sh` to test — `all` would start four
  container syntheses. Verification: `bash -n`, plus
  `generate.sh bogus` must exit 2 with the usage line in <1 s (proves
  validation precedes docker). The no-arg path is verified by
  inspection (`${1:-all}` has no unbound path); state that honestly
  in the commit message — a full no-arg regen is hours of container
  time and is not part of this fix.

### F3 — results.md numeric corrections (Low)

In the 2026-12-01 entry (`docs/results.md`, ~line 12164 onward):

1. `+3-line` → `+2-line` for the `timing::phase` scope (verified
   above).
2. Replace the untimed-residue sentence. Current text claims
   "5–35 ms (<1% of wall) at every size". Corrected, using the
   verified table above — suggested wording (implementer may polish,
   numbers must match the log):

   > Untimed residue = wall − STA-elapsed − load phases (= wall −
   > Σphases to within a few ms; `elapsed=` covers the non-load
   > phases) = **5–35 ms per rep**,
   > roughly flat across a 76× cell range — process spawn/arg
   > parse/teardown plus contention descheduling, not a scaling
   > term. Share of wall: ~2–10% on s1's sub-second runs, 1.6–2.4%
   > on s2, ≤1.5% on s3, ≤0.6% on s4. The instrumentation.md
   > 5%-of-wall tripwire is exceeded only in relative terms on s1;
   > the residue is constant in absolute terms vs size, so it cannot
   > hide a superlinear term — phase coverage is complete and no
   > further instrumentation was needed.

3. Update the log citation path per F1.

### F4 — Contention paragraph: remove the untraceable 586 ms (Low-adjacent, required by "Re-verify")

The "Contention magnitude, honestly bounded" paragraph cites
`elapsed=586 ms` for "an earlier same-binary smoke run on s3" — a
number present in no committed log. Rewrite it using only logged
evidence. Verified building blocks (all from the two committed
logs):

- Earlier session `tests/designs/latchscale/sta-scale-s123-20261130-235904.log`
  (~23:59 JST, same binary): s1 `elapsed=` 17.58–411.62 ms,
  `sta.eval.walk` 0.52–17.96 ms; s3 `elapsed=` 1406.86–2278.55 ms
  (median 1,917.55).
- Matrix session `tests/designs/latchscale/sta-scale-final-20261201-002952.log`:
  s1 `elapsed=` 175.7–398.0 ms; s3 `elapsed=` 1408.0–1974.0 ms
  (median 1,771); within-matrix wall spreads s3 1.50–2.05 s,
  s4 4.89–6.06 s.

Suggested honest framing: two logged sessions ~30 min apart on the
same contended box agree on s3/s4 within ~1.4×, while s1 walls differ
by up to ~10× between sessions — contention inflates small-size
walls most; treat all absolute walls as upper bounds. A quiet-machine
re-run would tighten the law but is not expected to change it.

**Second inaccuracy in the same paragraph to fix while rewriting**:
it claims "RSS (96.9–101.1 MB both sessions)". Verified: final s3 RSS
= 96.9–101.1 MB but s123 s3 RSS = **99.0–103.8 MB** — the union across
sessions is ~96.9–103.8 MB. Restate as e.g. "s3 peak RSS 96.9–103.8 MB
across both sessions" (RSS is contention-insensitive but not
bit-identical run-to-run). Every deterministic count (endpoints,
slacks, pulse checks) *is* session-invariant — that part stands.

If the implementer judges a fresh quiet-machine s3 rep worthwhile,
they MAY run `SIZES="s3" REPS=1 sh kurena/tasks/sta-scale-bench/
measure.sh <log path under tests/designs/latchscale/>` and cite that
log — only if the box is actually quiet; do not fabricate a
"lighter load" characterization for a contended run.

### F5 — Re-verify (acceptance)

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `bash -n tests/designs/latchscale/generate.sh`,
  `sh -n kurena/tasks/sta-scale-bench/measure.sh`
- `tests/designs/latchscale/generate.sh bogus` → exit 2, usage on
  stderr, returns in <1 s.
- `git status` clean of root-level `sta-scale-*.log` after the move.

No Rust code changes are expected → **no Cargo.toml version bump**
(functional-change rule does not apply to scripts/docs/log moves).

## Files

- `tests/designs/latchscale/sta-scale-final-20261201-002952.log` — moved here from repo root (git mv)
- `tests/designs/latchscale/sta-scale-s123-20261130-235904.log` — moved here from repo root (git mv)
- `tests/designs/latchscale/generate.sh` — F2 arg handling
- `kurena/tasks/sta-scale-bench/measure.sh` — F1 default OUT path + usage comment
- `docs/results.md` — F3 numeric corrections + F1 citation path + F4 contention rewrite
- `.gitignore` — F1 root-anchored `/sta-scale-*.log` insurance
- `docs/benchmarks.md` — expected **untouched** (its numbers were not flagged; re-check after F3/F4 edits that no claim depends on the corrected figures)
- `kurena/tasks/sta-scale-bench/design/` — these docs
