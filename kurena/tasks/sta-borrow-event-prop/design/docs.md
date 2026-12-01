# sta-borrow-event-prop — docs

## Revision requirements (R1 — post-review)

The base entries below landed but were rejected on review; the
revision must fix:

1. **Census entry completeness** — the v0.17.5 census paragraph
   recorded only `cone_pins`/slots/max/total. Paste the *complete*
   `borrow_cone_census` `--nocapture` output per fixture (max/mean/
   p50/p99, histogram, class split, cap-demand `{4,8,16,32}`, prune
   impact, `eval_ms` uncapped vs capped) after the R1.2
   instrumentation re-run (`census.md`).
2. **`docs/status.md` was missed entirely** — it still reflects
   v0.17.3 (review MEDIUM 2). Required updates (`steps.md` R1.4):
   - **E3 row**: add the `sta-borrow-event-prop` clause — per-launch
     `ArrivalEvent` state on the borrow cone (v0.17.4–v0.17.6), the
     `u_la3/D` symptom fixed exactly, strict tests now `*_pinned`
     twins against `reference.pinned.json` with the residual named.
   - **Last-updated chain** (line ~8): prepend the v0.17.6
     `sta-borrow-event-prop` review-follow-up entry; demote the
     current head to `Previous:` per the chain's format.
3. **SPEF residual named as follow-up, not absorbed** — the
   remaining strict fields are different root causes: min/hold-side
   launch pairing (`par_min`/`dom_min` fallback selects a different
   launch than OpenSTA's per-path scoring) and the pre-existing SPEF
   gated-clock slew divergence. `docs/results.md` and the `status.md`
   E3 residual cell must name them explicitly as the follow-up —
   they are **not** this ticket's borrow-propagation scope (review
   ruling).
4. **Itemized revision block** — `docs/results.md` gets a dated
   revision entry: each R1 item, what changed, measured effect
   (including the `min_only` census verdict and any endpoint deltas
   R1.3 produced), wall time.

## `docs/results.md` (base entry — landed, supersede census block)

Append dated entries (English, per AGENTS.md §2 — every comparison
recorded, failures kept):

1. **Census entry** (step 3): date, fixtures (`latch_parasitic`
   zero-wire, `latch_parasitic` SPEF, `latchscale` s1), cone pin
   counts, event distribution (max/mean/p50/p99 + histogram), cap-demand
   table for `{4,8,16,32}`, uncapped-vs-capped `eval_sta` wall time,
   chosen `EVENT_CAP` + one-line justification.
2. **Step-4 delta entry**: per moved fixture (`latch_parasitic` both
   modes, `latch_borrow`, `latchscale`), WNS/TNS/hold + endpoint-field
   deltas vs pre-change baseline, `sta` wall time.
3. **Final entry**: strict-test outcome (green or re-pinned + residual
   field list with magnitudes), `u_la3/D` arrival before/after
   (4.251 → ~2.130 ns expected), full `sta_edge` matrix status,
   `cargo test --workspace --profile verify` + clippy results, wall
   time vs baseline, cap-sensitivity result for `latchscale`.
4. Any escalated residual (slew-reuse reappearance, cap accuracy loss)
   gets its own entry with root cause — never folded silently into a
   pass.

## `docs/e3-sta.md`

Update the latch/borrow paragraph (the section that currently
describes the collapsed-arrival residual — find via the `latch` /
`borrow` mentions around the E3 latch discussion): state that
per-launch `ArrivalEvent` state now lives on the borrow cone, latch-`D`
endpoints are scored per launch event, `EVENT_CAP` bounds the table,
and point at the `results.md` census + delta entries. Keep it to what
the code does — no claims beyond the recorded numbers.

## `docs/status.md`

**R1 — this file was never updated by the base implementation**
(review MEDIUM 2): it still reflects v0.17.3. The revision must:

- **E3 row**: update the latch/borrow residual line — the
  `latch_parasitic` strict-test status is now *pinned-with-lineage*
  (`*_pinned` twins vs `reference.pinned.json`; OpenSTA
  `reference.json` untouched), the `u_la3/D` borrow-launch collapse
  is fixed, and the remaining residuals are named as follow-up
  (min/hold-side launch pairing; SPEF gated-clock slew divergence).
- **Last-updated chain**: prepend the v0.17.6 revision entry in the
  established `Last updated: <date> (...)` / `Previous:` format.
- Cross-check tolerances table needs no change unless a tolerance
  moved (it shouldn't — the fix improves accuracy toward OpenSTA,
  not away).

## Version

Base: `0.17.3` → `0.17.4` → `0.17.5` already landed. **R1:**
`0.17.5` → `0.17.6` in the same commit as R1.1 (the first functional
change; `Cargo.lock` regenerated). Per AGENTS.md §5 the bump rides
the functional commit, not a separate one.

## Files

- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `Cargo.toml`, `Cargo.lock`
