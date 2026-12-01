# docs — `docs/results.md` entry + `e6-drt.md` + `status.md` (rev 2)

Rev-2 status: **the `docs/results.md` entry and the `e6-drt.md`
paragraph already landed in wip `189d6f8`** and are complete —
cross-tab, per-reason `neg_attach_stub` fractions (both summed and
per-pin denominators), verdict ("attach-side negotiation is
exhausted"), byte-identity proof, what-ran, residuals. What remains
is *confirming* the entry against fresh runs and one optional
`status.md` touch. Do not rewrite the entry; amend only on
contradiction.

## 1. `docs/results.md` — verify, don't rewrite

The entry (end of file, `### 2026-12-01 — drt-attach-refusal-census`)
already satisfies every acceptance bullet:

- dated entry with the printed cross-tab for **both** designs;
- per-reason fractions of `neg_attach_stub` pins with both
  denominators stated (`refusal_skips` summed vs
  `refusal_pin_skips` per-pin);
- explicit verdict + named follow-ups (`e6-negotiation` §2.4
  displacer rip-up, §3.4 wave steering — both already ticketed on
  dev as `drt-displacer-ripup` / `drt-wave-steer`);
- byte-identity proof incl. the honest picorv32-digest residual.

Remaining obligations:

- **Phase D print check** (`steps.md`): the gcd crosstab block must
  reproduce the entry's numbers. If it does, the entry stands
  untouched.
- **"What ran" accuracy**: the entry claims workspace verify +
  clippy green. If the fresh Phase B runs match, leave it. If the
  fresh run fails or was never actually completed before the
  timeout, correct the claim in the same commit as the fix — an
  entry must never claim a run that did not happen (E0 rule 9).
- If Phase C adds the picorv32 literal pins, add one clause to
  "What ran" naming them (they are transcribed literals, not a new
  measurement leg — say exactly that).

## 2. `docs/status.md` — optional Last-updated prepend (flagged)

House convention prepends a `Last updated: <date> (<task> — …)`
clause per landed change (see the `drt-provisional-attach` /
`drt-res-hist` entries). This task is measurement-only with **no
version bump**, so the prepend would read e.g.:

> `drt-attach-refusal-census` — per-pin attach-refusal census +
> probe cross-tab; `neg_attach_stub` refuses `empty` on every pin
> (gcd 53, picorv32 1,539), skips split `not_in_tree`/`foreign_gate_
> off` only; attach-side negotiation exhausted, residue is
> tree-reach + hard-iter foreign gating (`docs/results.md`).

It is **optional**: the spec `## Files` does not list `status.md`,
the change is observational, and the E6 table row's follow-up
naming already stands. Include it for convention parity unless the
card reviewer prefers the minimal diff — same flag treatment as
the rev-1 `e6-drt.md` paragraph (which did land).

## 3. `docs/e6-drt.md` — DONE

The instrumentation paragraph is in the wip (~L897–910, after the
`AttachStats` sentence) and matches the as-built API. No further
touch.

## 4. Test doc comments — DONE

`test_unrouted_probe_gcd`/`test_unrouted_probe_picorv32` comments
already reference the census join and `docs/results.md`. If §4b
pins land, extend the picorv32 comment's census sentence to say
the cells are literal-pinned (one clause, same commit as the
asserts).
