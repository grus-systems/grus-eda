# sta-launch-pairing — steps

Ordered, committable units. Ordering constraints are load-bearing:
baseline recount before instrumentation, probe evidence before any
fix, per-mechanism commits, re-pin last. A red gate stops the
pipeline with the failure recorded in `docs/results.md`.

## Step 0 — branch + baseline (no code)

- `git status` clean on `kurena/sta-launch-pairing`.
- Confirm `cargo test --workspace --profile verify` + clippy
  `-D warnings` green (or record baseline failures).
- Re-run the two `*_pinned` strict tests to confirm they pass
  against the pinned file; cite `PINNED.md`'s 19/19 residual —
  the recount itself happens in Step 1.

**Gate:** baseline green.

## Step 1 — probe: instrumentation + OpenSTA runs + attribution

- Add the temporary our-side instrumentation per `probe.md` §A
  (env-gated dumps; uncommitted or committed-then-reverted —
  decide and record).
- Run §B OpenSTA measurements (min-side both modes, max-side
  spef + missing zero-wire fields, `Q`-pin vertex arrivals both
  modes).
- Harvest §A dumps at all listed pins.
- Recount the strict residual vs `reference.json` (§A.4) to
  reconfirm 19/19 both modes (or 18 if `sta-pulse-width-row`
  landed).
- Write the attribution table (`probe.md` §C) into
  `docs/results.md` — one row per residual family, each naming
  mechanism + evidence + predicted fix site.
- **Commit boundary**: probe transcripts may be committed under
  the fixture dir (`probe_*.txt` convention); instrumentation
  itself is not committed.

**Gate:** every residual family has a named mechanism with
evidence; no fix has been attempted yet.

## Step 2 — implement the probe-selected fix(es)

- One commit per mechanism/family (parity masks vs field fix vs
  propagation fix are independent — do not mix).
- Version bump `0.18.2 → 0.18.3` in `Cargo.toml` + `Cargo.lock`
  with the first functional commit (AGENTS.md §5).
- After each fix: recount residual vs `reference.json` (§A.4
  method), record per-endpoint deltas in `results.md`.

**Gate:** `cargo test --workspace --profile verify` + clippy
green; residual count strictly decreased or unchanged-with-
re-attribution (a sideways move that re-attributes a family to a
*named different* cause is acceptable only with evidence).

## Step 3 — regression diff (the both-parity surface)

If mechanism 1 landed (`par_min = 0b11`):

- Full `sta_edge/*` fixture sweep + design-golden STA comparisons
  (`gcd`, `picorv32`, `aes`, `ibex`, `jpeg` per their
  `generate_*_ref.sh` goldens) — diff every endpoint field,
  not just the fixture.
- Specifically hunt the added-candidate surface: endpoints whose
  `min_slack` decreased (more conservative) or that newly defer
  via `pair_ok` multi-bit semantics; `wns_min`/`tns_min`
  aggregates.
- If a non-latch_parasitic fixture regresses beyond tolerance,
  the parity fix is too broad — scope it (e.g. `pair_ok` any-`g`
  semantics per `api.md` §A.2) or re-attribute.

**Gate:** no unexplained regression on any fixture; every moved
field explained by the named mechanism.

## Step 4 — residual accounting + re-pin

- Recount final residual vs `reference.json` both modes; compare
  against Step-1 baseline (19/19 or 18).
- `generate_pinned.sh` → regenerate
  `latch_parasitic.reference.pinned.json`; update `PINNED.md`
  residual table; any remainder gets its own named cause.
- Verify `hold_violations` and `wns_min`/`tns_min` still pass
  STRICT (acceptance: resolved or re-attributed — they were
  already matching; the parity fix could move `wns_min`).

**Gate:** `*_pinned` twins green against regenerated pinned file;
`assert_u_la3_d_max_arr` still exact vs golden.

## Step 5 — docs

- `docs/results.md` final entries per `docs.md`.
- `docs/e3-sta.md` latch paragraph update.
- `docs/status.md` E3 row + last-updated chain.

**Gate:** all docs committed; full verify + clippy green.

## Step 6 — cleanup

- Remove temporary instrumentation (if not already reverted).
- `git status` clean except intended files; no stray probe
  scripts outside the fixture dir.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock`
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (pinned re-gen via
  `generate_pinned.sh`, `PINNED.md`, optional `probe_*.txt`)
- `kurena/tasks/sta-launch-pairing/design/`
