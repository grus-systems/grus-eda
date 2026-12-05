# drt-neg-wave-blockers — Docs

## `docs/results.md` — appended entry (chronological, end of file)

Follow the `drt-attach-blocker-scope` entry's shape:

- Header: date, ticket slug, one-paragraph mechanism summary
  (wave-death blocker records carried `(layer, kind)` only →
  `WaveBlocker{layer, kind, owner}`; attribution showed `neg_wave`
  pins die on committed `Net` routes mostly outside the
  attach-census re-queue set → extension union).
- Phase-A attribution table: per design/posture — paired vs
  unpaired `NoPath` nets, (cause × kind) counts, distinct
  kind-2 owner nets, overlap vs `AttachCensus.blockers` universe,
  top-owner frequency. This is the acceptance's named-mechanism
  evidence; quote the planning-pass scratch numbers and the
  committed `WB|` census lines.
- Before/after table per posture: unrouted nets, unrouted pins,
  `neg_wave`/`neg_wave_obs_frontier`/`neg_wave_unattributed` pins,
  route_digest, DEF xxh3 (they *will* differ on s4 — state it).
- DRC/antenna comparison pre vs post s4 DEFs (both designs).
- Determinism statement (which runs, which digests matched).
- Prove-red result.
- Explicit "what was run / not run" per AGENTS §2/§9 — name the
  exact legs and steps.
- Keep failed/divergent runs in the log with root cause if any
  leg surprises (e.g. if unrouted nets increase, the entry
  records it and the ticket's acceptance decides).

## `docs/e6-drt.md`

- §7 probe/root-cause description (~1051–1107): the
  `UnroutedNet.blockers` record gains `WaveBlocker{layer, kind,
  owner}` — owner = `NetId` for kinds 1–3, `None` for `Obs`;
  probe `wave_evidence`/`probe_blockers` carry the same record;
  pairing/classification unchanged (`drt-neg-wave-blockers`).
- The attach-blocker rip-up extension paragraph (~786–840): the
  re-queue set now unions wave-death kind-2 (`Net`) owners from
  hard-iteration `unrouted` records alongside the
  `AttachCensus.blockers` sets — same one-shot window, same
  `displacer` gate, same bounded budget; mechanism and gating
  narrative updated, "Measured:" tail gets post-change numbers.
- The `blockers`/census note (~1128–1141): record shape update.
- Check ~582/~640 (offer table) and any "blockers" mention for
  record-shape drift.

## `docs/e6-negotiation.md`

- Rip-up/bad-set section: the blocker extension's input set gains
  the wave-death owner source — amend wherever the extension is
  described as attach-census-only; keep the `BothParties`
  byte-identity argument (it extends verbatim — a cleanly-
  committed wave blocker is immortal under `BothParties` too, so
  the gate stays honest).

## `docs/status.md`

- E6 row: update residual figures with post-change s4 numbers
  (unrouted nets/pins, `neg_wave` pins) once measured; note
  BothParties byte-identical.
- Header "Last updated" line: prepend the new version/date entry
  per convention (v0.18.10 `drt-neg-wave-blockers` …).

## Committed extracts (`.log` convention)

Per `tests/designs/{gcd,picorv32}/` naming precedent
(`*.drt.neg-attach-stub.*.log`, `*.drt.attach-blocker-scope.*.log`):

- `gcd.drt.neg-wave-blockers.s4.log` — post-change s4 leg output
  (crosstab + `WB|` census + digests)
- `gcd.drt.neg-wave-blockers.default.log` — post-change default
  leg (non-regression evidence; digests must equal the committed
  pre-change values)
- `picorv32.drt.neg-wave-blockers.s4.log`
- `picorv32.drt.neg-wave-blockers.default-steer.log`

Only legs actually re-run get extracts; trim probe boilerplate to
the crosstab/census/digest/summary sections per the existing
extracts' shape. Baseline (pre-change) logs stay in `runs/`
scratch — they reproduce already-committed v0.18.9 values.

## Version

`Cargo.toml` `[workspace.package] version`: 0.18.9 → 0.18.10
(patch — quality fix on the negotiation path), same commit as
the Phase-B code change per AGENTS §5. Phase A (record shape)
lands in its own commit first — output-invariant, verified by the
unchanged-literals gate (steps.md Step 3).
