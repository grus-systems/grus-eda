# docs — record spec for the implementation

`docs/results.md`'s 2026-11-30 `drt-res-hist` entry is committed
measurement history — sweep tables, plateau numbers, the
picorv32 infeasibility record, and the §2.4 trigger note are
immutable. This ticket **appends**; it never rewrites or softens
them. Same rule as `drt-res-hist/design/docs.md`.

## `docs/results.md` — two dated entries (or one entry, two marked sections)

**Entry 1 — profile (landed inside `fd108d0`, BEFORE the fix was
chosen — ordering preserved per commit-hygiene note below):**

- Machine context + leg commands verbatim (measurement.md §3).
- Counter tables per leg: Leg A (gcd step-4), Leg B (picorv32
  step-0), Leg C (picorv32 step-4 bounded/sampled — labelled
  partial if killed, with kill wall time and last counters).
- `sample` collapsed-stack attribution for Leg C.
- The named hotspot class and the decision-matrix row that
  selects the fix — this is acceptance item 1's evidence.
- Explicit "not run" notes (e.g., legs not yet executed, host
  contention).

**Entry 2 — fix + gate (lands at steps.md R3):**

- Fix chosen, why (profile evidence → matrix row), commit ref.
- Before/after table: picorv32 step-4 vs step-0 — `route_ms`,
  unrouted census, `iter_prov` tail, peak RSS; gcd step-4 same
  fields vs its own step-0/frozen columns; honest regression
  numbers if the gain shrank.
- Cost-model-moved note + sweep table if Leg D ran.
- Gate outcome: bound met + evidence good → decision card
  presented (data table, options, recommendation — the flip
  itself is the user's call); bound missed → `RES_HIST_STEP_DEFAULT
  = 0` stands, with the numbers that say why. A negative result
  is a complete deliverable, not a failure.
- Step-0 identity confirmation (digests + DEF diff result).

## `docs/e6-negotiation.md` — §2 + §6

- §2 constants table: update **only for knobs that moved** —
  `RES_HIST_QUANTUM_SCALE`, `RES_TERM_CAP`, or a changed
  `RES_HIST_STEP_DEFAULT` (only via approved card). `RES_HIST_STEP`,
  `RES_HIST_CAP` rows get a results.md pointer if semantics
  shifted (e.g., cap now bounds the per-edge term, quantum now
  scaled).
- §2 mechanism text (§2.1–2.2): untouched unless a fix changes
  what a "cell" or the demand rule *is* — R1 memo, R2b storage,
  R2c gate are implementation detail; R2a/R3a/R3c change the cost
  model and need a sentence each.
- §6 knobs table: same rule — new consts get rows with their
  opt-in-only scope noted.

## `docs/e6-drt.md` — §7 res-hist paragraph

Update for whatever landed: the `ResStats` census (observability,
worth one sentence — it is the `GRUS_DRT_TIMING` `drt: res` /
`drt: attach`-style lines), the memo/cap/quantum/storage change
in cost-model terms, and the current ship posture line
(`RES_HIST_STEP_DEFAULT = 0` unless the card flipped it).

## `docs/status.md`

- "Last updated" line per convention if the gate outcome changes
  the mechanism's status (e.g., "opt-in, picorv32-feasible at
  step 4" vs "opt-in, picorv32 still infeasible — read-side cost
  profiled, see results.md").
- Known-gaps/residuals: update the res-hist residual line —
  post-merge step-4 measurements now exist; name what remains
  unmeasured (e.g., picorv32 step sweep if only step 4 ran).

## Commit hygiene

- Entry 1 commits as `docs:` ahead of the fix commit so the
  profile genuinely precedes the choice (acceptance ordering,
  auditable in `git log`).
  **Checkpoint reality:** `fd108d0` bundles entry 1 + the fix +
  instrumentation in one wip commit — the ordering is preserved
  inside the entry (split section precedes "Fix chosen") and by
  `/tmp/rescost/` leg timestamps (profile legs 23:41–01:58, fix
  binary 02:03). Do not rebase to split it; the audit trail is
  intact (`resume.md` §1).
- Entry 2 + e6 docs commit with/after the fix commits per
  logical unit; version bump rides the first functional commit
  (`Cargo.toml` patch — instrumentation counts as functional).
  **Checkpoint reality:** `fd108d0` shipped without the bump —
  owed as a standalone `chore:` commit (`steps.md` R1).
- Explicit paths only; agent trailer on every commit.

## Files

- `docs/results.md`
- `docs/e6-negotiation.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `kurena/tasks/drt-res-hist-read-cost/design/`
