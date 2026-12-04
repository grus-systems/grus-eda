# drt-attach-blocker-scope — Docs

## `docs/results.md` — appended entry (chronological, end of file)

Follow the `drt-neg-attach-stub` entry's shape (~17685–17814):

- Header: date, ticket slug, one-paragraph mechanism summary
  (blocker sets over-collected across clean/out-of-tree offer
  nodes → narrowed to in-tree `OFFER_FOREIGN` nodes at the census
  fold).
- Before/after table per posture: unrouted nets, unrouted pins,
  `neg_attach_stub` pins, `offer-blk blk_net`/`blk_pin` totals
  (the narrowing evidence), route_digest, DEF xxh3.
- DRC/antenna comparison pre vs post s4 DEFs (both designs).
- Determinism statement (which runs, which digests matched).
- Prove-red result (widened fold → gcd s4 digest reverted).
- Explicit "what was run / not run" per AGENTS §2/§9 — name the
  exact legs and steps.
- Keep failed/divergent runs in the log with root cause if any
  leg surprises (e.g. if unrouted moves unexpectedly, the entry
  records it and the ticket's acceptance decides).

## `docs/e6-drt.md`

- The attach-blocker rip-up extension paragraph (786–829): amend
  "`AttachBlockers` collected in `attach_offer`'s candidate scan"
  and "`AttachCensus.blockers` is populated only from
  `attach_offer`'s `AttachBlockers`" — owners are now collected
  per offer node and the census fold keeps only in-tree
  `cls != OFFER_CLEAN` nodes' sets (`drt-attach-blocker-scope`);
  mechanism, gating, and iteration budget unchanged. Update the
  "Measured:" tail with the post-scope numbers.
- The census paragraph (~1114–1126): the `blockers` exception note
  gains the same scoping clause.
- Check ~582/~640 (the `attach_offer` table description) for any
  "per-pin blocker accumulation" wording that needs the per-node
  correction.

## `docs/status.md`

- E6 row: update the `drt-neg-attach-stub` residual figures with
  the post-scope s4 numbers (unrouted nets/pins, `neg_attach_stub`
  pins) once measured; note BothParties byte-identical.
- Header "Last updated" line: prepend the new version/date entry
  per convention (v0.18.9 `drt-attach-blocker-scope` …).

## Committed extracts (`.log` convention)

Per `tests/designs/{gcd,picorv32}/` naming precedent
(`*.drt.neg-attach-stub.{s4,default-steer,attribution}.log`):

- `gcd.drt.attach-blocker-scope.s4.log` — post-change s4 leg
  output (crosstab + digests + offer-blk lines)
- `gcd.drt.attach-blocker-scope.default.log` — post-change default
  leg (non-regression evidence; digests must equal the committed
  pre-change values)
- `picorv32.drt.attach-blocker-scope.s4.log`
- `picorv32.drt.attach-blocker-scope.default-steer.log`

Only legs actually re-run get extracts; trim probe boilerplate to
the crosstab/digest/summary sections per the existing extracts'
shape. Baseline (pre-change) logs stay in `runs/` scratch — they
reproduce already-committed v0.18.8 values.

## Version

`Cargo.toml` `[workspace.package] version`: 0.18.8 → 0.18.9
(patch — bug-fix-class narrowing of an observational-feeding set),
same commit as the code change per AGENTS §5.
