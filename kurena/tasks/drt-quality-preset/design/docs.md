# docs — e6-drt.md, status.md, results.md, --help

## docs/e6-drt.md — two touch points

1. **CLI synopsis** (~L1514–1521): add `[--preset quality]` to the
   `grus-eda drt` usage block, and extend the trailing prose: the
   preset expands to exactly `--res-hist-step 4 --ripup-mode
   displacer`, conflicts with those two flags at parse time, and
   leaves every other knob free (`--max-iters` etc.). One or two
   sentences — the semantics table lives in `--help`, not the doc.

2. **Verdict paragraph** (~L953–965, end of the res-hist /
   `drt-s4-posture-eval` narrative): the current text ends
   "Verdict: **preset** — follow-up `drt-quality-preset`; the
   posture stays opt-in, no default flip." Update to record that
   the follow-up shipped: `--preset quality` is the named form of
   the measured argv (literal `res_hist_step=4` +
   `ripup_mode=displacer`, hard-error conflicts with the
   constituent flags), byte-identical DEF proven on gcd (in-suite
   CLI test) and picorv32 (sha256 vs the recorded explicit-flag
   anchor — pointer to the new `docs/results.md` entry). The
   keep-opt-in caveat for aes/jpeg-scale designs stays — the preset
   is opt-in, not a default.

Optional third touch: the `RES_HIST_STEP` const-table row (~L631)
may gain a short "(bundled as `--preset quality`)" clause — only if
it stays one line; skip if it crowds the table.

## docs/status.md

- **E6 row, Known-gaps cell**: the cell already carries "verdict
  **preset**, follow-up `drt-quality-preset`, posture stays
  opt-in". Amend to name the shipped surface: `--preset quality`
  (= `--res-hist-step 4 --ripup-mode displacer`, parse-conflict on
  the constituent flags) with the byte-identity evidence pointer.
  Keep it to a clause — the cell is already very long.
- **`Last updated:` line**: prepend a new dated entry naming
  `drt-quality-preset`, the version (`v0.18.14`), and the one-line
  outcome (named preset shipped, opt-in unchanged, byte-identical
  proof, docs/results.md entry). Follow the existing
  "Previous: Last updated: …" chaining style.

## docs/results.md — append dated entries (chronological `###`)

House style: date, exact commands, measured numbers verbatim,
extract filenames, honest caveats.

- `### 2026-12-06 — drt-quality-preset: preset surface + gcd
  byte-identity` — the flag/conflict semantics shipped, the new
  test names, the gcd preset-vs-explicit DEF comparison result
  (byte-identical; record the DEF sha256 from `shasum -a 256` of
  the two temp outputs or a dedicated rerun — the test asserts
  equality, the hash is the recorded evidence), prove-red record.
- `### 2026-12-06 — drt-quality-preset: picorv32 preset leg` — the
  exact argv (preset spelling), DEF sha256 vs the
  `0b9d6ccd29eb…` anchor (state explicitly which anchor was used
  and that `git diff 5f572a0..HEAD` showed no code drift, or record
  the fallback same-session pair if that path was taken), the
  census cross-check numbers (`unrouted=790`, pins 2,431,
  `iterations=20`, windows at 8/12/16), `route_ms`, extract
  filename, and the runs-dir path.

If implementation splits commits, the results entries can land in
the docs commit — they must land before the ticket closes.

## --help

No separate artifact: `cargo run -p grus-eda -- drt --help` renders
the new `preset` arg's `help` string plus the touched
`--res-hist-step`/`--ripup-mode` clauses (see api.md for the exact
wording). Verify manually during WP1 — there is no help-snapshot
test in the suite.

## Cargo.toml

`[workspace.package] version`: `0.18.13` → `0.18.14` (patch —
functional CLI addition while 0.x). Crate manifests use
`version.workspace = true`; only the root file changes. Same
commit as the code change (repo versioning rule).

## Files

- `docs/e6-drt.md`
- `docs/status.md`
- `docs/results.md`
- `Cargo.toml`
