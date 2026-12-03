# steps — ordered work plan

Each step ends at a gate; do not start the next step until the gate
passes. Legs that take >5 min run detached in the **main checkout**
per overview.md's hard constraint.

## Step 0 — parity targets (no code)

Record, in the implementation notes / commit message of step 1:

- gcd s4 displacer baseline: `unrouted=53 routed=216 guided=269`,
  `route_ms≈4578`, DEF extract already committed under
  `tests/designs/gcd/` (`.log` convention).
- picorv32 s4 displacer iter vectors from the killed 2026-12-03 leg
  (in `docs/results.md`): `bad` 6,744/4,778/4,087/3,700/3,457,
  unrouted-per-iter 62/95/110/118/124 — the post-fix leg must
  reproduce these through iter 5 at minimum.
- Work-counter baselines: the `drt: res iter=` lines
  (`cells_write`/`keys_write`/`fhits`/`demand_keys`/`map_len`) and
  `drt: phases` sums from any prior instrumented leg — fixes must
  not move them (they're observational, so identical code paths
  produce identical numbers; a moved counter means a semantic
  change slipped in).

Gate: targets written down; nothing built yet.

## Step 1 — census instrumentation

Implement `census.md` exactly: mem.rs helpers + iter-line fields +
`commit i/N` throttled lines + `map_est=` on `drt: res`. One
commit. Bump workspace version 0.18.4 → 0.18.5 (patch —
observational/internal).

Gate: `cargo test --workspace --profile verify` +
`cargo clippy --workspace --all-targets -- -D warnings` green;
`cargo build --release -p grus-eda` succeeds.

## Step 2 — M0 smoke + M1 attribution leg

- M0: gcd s4 leg (command in attribution.md). Gate: all new fields
  present and sane (`outcomes_r+p` ≈ bad count, `resmap=` in the
  expected ~50–150 MB range for gcd, `commit` lines appear ~16×).
- M1: picorv32 s4 leg detached + `vmmap -summary`/`sample`/
  `memory_pressure` samplers per attribution.md. Stop conditions as
  specified. This leg may take 1–2+ h — run it detached and do
  Step-3 prep (read options.md rows, pre-write test scaffolding)
  while it runs, but do not commit fixes until M1 names terms.

Gate: M1 produces ≥3 `drt: mem iter=` lines with the new fields +
a vmmap series + a written attribution (which decision-table row
or rows fired). Record the growth curve in the commit message.

## Step 3 — fixes, one commit each

For each selected option (options.md selection rule):

1. Write/adjust the unit pin FIRST where a test seam exists
   (tests.md), watch it go red if the fix is behavioral, then
   implement.
2. `cargo test --workspace --profile verify` + clippy green.
3. M0 gcd leg — digest/census/`route_ms` parity gate **before**
   any picorv32 re-run. A moved gcd digest stops the line: the fix
   is not output-invariant, demote to residual.
4. Commit (version already bumped in step 1 — do not re-bump for
   same-ticket follow-ups unless a commit lands on `dev` first;
   if it does, bump again per convention).

Gate per fix: gcd parity green.

## Step 4 — picorv32 post-fix leg

Same M1 command/outputs dir convention (new subdir or `-postfix`
suffix on the DEF/log names — keep the M1 baseline files
untouched). Stop conditions identical.

Gate: either iter-8 census reached with phys_footprint ≤ ~14 GB,
or the residual term is named with a measured floor (e.g.
"AttemptCache accounts for 1.5 GiB; outcomes chunked to 512;
remaining growth is X GB/iter in <field> — residual because
<reason>").

## Step 5 — docs + verify

- `docs/results.md`: entries for M0/M1/post-fix legs — date,
  design, config, footprint curve, dominant term(s), fix commits,
  final numbers or RAM floor. Include the killed-leg comparison.
- `docs/e6-drt.md` §7: update the resident-footprint paragraph with
  the new census fields and the post-fix bounds.
- `docs/status.md`: only if the DRT posture line changes (e.g.
  s4+displacer moves from "memory-blocked" to "completes").
- Committed extracts: small `.log` files under
  `tests/designs/<d>/` per convention (iter mem/res lines + emit
  census, not full raw logs).
- Final: `cargo test --workspace --profile verify`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo build --release` — all green on the final tree.

## Explicit non-goals for the implementer

- Do not run `kurena` pipeline commands; this design is consumed by
  the pipeline's implement stage.
- Do not touch `.kurena/` internals.
- Do not commit anything under `runs/` (gitignored anyway) or the
  multi-GB raw logs — extracts only.
- Do not weaken `ATTEMPT_CACHE_*`/`RES_HIST_*` constants as a
  "fix" without the census evidence and an invariance argument —
  constant changes that alter routing inputs are residuals.
