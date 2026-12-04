# decision — pre-registered selection rules

Two questions, answered in `docs/results.md` with the leg numbers.

## Q1 — which fix ships

After the attribution leg (`attribution.md`), apply the first
matching row; more than one may ship if the counters say so, each
as its own commit with its own invariance gate.

| attribution reading | ship | invariance argument |
|---|---|---|
| `cl_tests ≫ cl_notch_pairs` (scan rejects most map entries) | **O1** spatial index | superset enumeration + unchanged `notch_axis`/`seen`/`cand.insert` ⇒ literal `cand` identical |
| `cl_pair_evals ≈ cl_seen_skips`, `cl_try_fills` small | **O2** cand rect-key dedup | adjudication-relevant stream identical (min-`PieceKey` rep pops first; removed pops were guaranteed `seen`-skips); literal `cand` differs — disclosed as observational |
| both terms material | O1 then O2 (separate commits, re-measure between) | each gated independently |
| pops ≈ genuine distinct pairs (`cl_try_fills` large, `cl_seen_skips` small) | **named residual** — no output-invariant fix inside scope; record floor in `docs/status.md` | n/a |
| `cl_void_*` material and O1/O2 don't move wall | O4 void-add skip (only with zero-notch counter proof) | verified no notch pairs ⇒ identical `cand` |

O3 (container) is a micro-opt considered only if pops still
dominate after O1+O2 and a cheaper `pop_first` is the measured
residual — not a first move.

## Q2 — posture

This ticket is a pure performance fix on an already-optional
posture (`--res-hist-step 4 --ripup-mode displacer` is not the
default). There is no default-flip question: whatever ships,
default routing behavior and the steered-default picorv32 posture
are untouched. The deliverable is the iter-6 `closure=`/`cl_pairs`/
`search=` reduction plus identical DEF/counters.

## Hard gates (all required to call it done)

1. picorv32 s4 iter-6 re-measured: `closure=`, `cl_pairs`, iter
   `search=` reduced vs the 5,757.7 s / 2,838,378,295 /
   5,807.8 s baseline; full-leg `route_ms` + `unrouted=1452` + DEF
   sha256 `3804c7bf…` recorded (full leg if feasible;
   straggler-iter A/B acceptable with rationale — iter-6 is ~97 %
   of the leg's closure wall).
2. Output-invariant: gcd s4 parity legs byte-identical res lines +
   DEF digest; picorv32 DEF sha256 identical; routing-decision
   counters identical (`drt: res`, `drt: iter` non-time,
   `pq_pops`/`deaths`/`paint`/`rounds`, `ec_memo_*`,
   `cl_fills`/`cl_rejects`/`cl_fixr`/`cl_fpr`/`cl_voids`/`cl_solid`).
3. `cand`/pop-order/`PieceKey.next` argument written in the design
   doc and upheld by the unit pins (`tests.md`).
4. No regression: gcd s4 `unrouted≈53`; steered-default picorv32
   posture untouched or re-verified.
5. `cargo test --workspace --profile verify` + clippy `-D warnings`.

## What is NOT decided here

- Whether the genuine frontier itself can be shrunk — that is
  output-affecting and out of scope; if attribution lands on the
  residual row, the floor is documented, not fixed.
- jpeg/other-design legs beyond the optional spot check in
  `steps.md`.
