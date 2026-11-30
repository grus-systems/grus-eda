# docs — `docs/results.md` entry + `e6-drt.md` note

## 1. `docs/results.md` — dated entry

Append a new `### YYYY-MM-DD — drt-attach-refusal-census: …` entry
after the `drt-provisional-attach` block (end of file today). Match
the house format: motivation paragraph naming what was measured
and why, per-design tables, "What ran" (E0 rule 9), residuals.
Suggested skeleton — fill every `…` from the committed test output,
never hand-write (E0 rules 1–2):

```markdown
### YYYY-MM-DD — drt-attach-refusal-census: per-pin attach-refusal
attribution (measurement only)

`drt-provisional-attach` proved Mechanism B inert on the measured
designs (`prov_painted=0` — cleans always win the attach sort), so
the `neg_attach_stub` residue's refusals resolve elsewhere. This
task measures *where*: a per-pin attach census
(`AttachCensus` — observational only, the per-pin counterpart of
`AttachStats`; written by `try_pin_paint`/`route_one_net`, folded
by `route_prepared` in `bad` order, returned beside `RouteDb` —
never read by a routing decision, never serialized) records each
member pin's LAST `try_pin_paint` outcome per attempt — attached
elem kind, `reject_exhausted`, `empty` with a skip-reason
histogram, or `not_attempted` — joined per-pin with the probe
`RootCause` via `probe::attach_crosstab`.

**Headline: …** — one paragraph answering the spec's verdict
question directly: of the `neg_attach_stub` pins, the fraction
refusing for each reason, and whether any reason maps to a
buildable mechanism (immovable-obs escape, Reject-exhaustion
retry policy, gate-off negotiation residue) or the residue is
geometric/access-side. Name follow-up ticket(s) or state
"attach-side negotiation is exhausted".

**Cross-tab** (printed by `test_attach_census_gcd` /
`test_unrouted_probe_picorv32`, reproducible via the committed
commands in "What ran"):

| RootCause \ attach outcome | gcd | picorv32 |
|---|---|---|
| `neg_attach_stub` → `reject_exhausted` | … | … |
| `neg_attach_stub` → `empty` | … | … |
| `neg_attach_stub` → `not_attempted_*` | … | … |
| (other classes — full table transcribed or referenced) | … | … |

**`neg_attach_stub` skip-reason breakdown** (the `empty` pins'
last-call histograms, summed): `tried`/`immovable`/
`foreign_gate_off`/`mask_skip`/`nonadjacent`/`not_in_tree`/
`layer_mismatch`/`no_arc`/`no_proj_window`/`no_access` — per
reason counts and fraction of the class's pins, per design.

**Per-design blocks** — gcd and picorv32 sections in the
provisional-attach style: census summary counts, digest/iter
literals unchanged, `route_ms`/RSS if re-measured (the census
legs re-run the same tests — record what actually ran).

**Byte-identity proof**: `GCD_ROUTE_DIGEST`,
`GCD_OCC_OFF_DIGEST`, `iter_prov`/`iter_progress` literals,
goldens — all unchanged; `generate_drt_ours.sh gcd` +
`check_drt_ours.sh gcd` empty `git diff` (or the picorv32
_digest-identical deferral, named).

**What ran** (E0 rule 9): the exact `cargo test` commands for
both legs (incl. `--ignored` + `--release` for picorv32),
`cargo test --workspace --profile verify`, clippy, prove-it-red
flips, golden legs.
```

### Verdict-writing guide (for the implementer, not the entry)

The verdict paragraph must be derived from the printed tables:

- `neg_attach_stub` × `reject_exhausted` dominant ⇒ the residue is
  `close_self_spacing` Reject exhaustion of *clean* candidates —
  the named §3.2 fill-level edge case; a retry-policy/ordering
  follow-up is the supported ticket.
- `neg_attach_stub` × `empty` with `immovable`/`tried`-immovable
  dominant ⇒ `Obs`/`ObsPin`-sealed candidates — the immovable-obs
  escape is the named follow-up (distinct from `neg_attach_port`,
  which stays topo-stage).
- `foreign_gate_off` dominant under `hard == true` records ⇒
  negotiation residue — foreign `Net`/`Pin` marks are the only
  blockers and Mechanism B already proved they never pool to a
  win on these designs; state whether the soft-iter records show
  the same pins ever had a clean candidate (the census cannot see
  soft-iter *outcomes* for unrouted pins — last attempt is always
  hard — so gate this claim carefully: `foreign_gate_off` counts
  on the hard record are expected for foreign-blocked candidates
  and are only meaningful beside `consumed_* == 0` and the other
  skip fields).
- `mask_skip`/`nonadjacent`/`not_in_tree`/`layer_mismatch`/
  `no_arc`/`no_proj_window`/`no_access` dominant ⇒ geometric or
  access-side residue — attach negotiation is exhausted for this
  class; name the geometric follow-up (or none — "exhausted").
- `not_attempted_pre_attach` ⇒ the pin never reached extraction
  in the hard iter (wave death) — those pins are `neg_wave`
  territory; if they appear under `neg_attach_stub` it is a
  classifier/census boundary worth naming honestly.
- Mixed `empty` populations: report the dominant skip field per
  pin is NOT defined — the breakdown is per-candidate counts, so
  fractions are over *candidate skips*, and per-pin reason
  fractions use the outcome tokens (`reject_exhausted`/`empty`/
  `not_attempted_*`). Say exactly which denominator each fraction
  uses.

## 2. `docs/e6-drt.md` — instrumentation paragraph (proposed)

Extend the **Instrumentation** paragraph (~L893–899, after the
`drt: attach` `AttachStats` sentence) with ~4 lines in the same
style:

> The same flag prints a post-route `drt: attach-census` summary
> (outcome-kind counts). Independently of the flag,
> `route_nests_with_progress` returns an `AttachCensus` beside the
> `RouteDb`: per member pin, the terminal outcome of its last
> `try_pin_paint` call in its last route attempt — attached elem
> kind, `reject_exhausted`, `empty` with a skip-reason histogram,
> or `not_attempted` — with the attempt's `hard`/`prov_enabled`/
> `iter` context. `probe::attach_crosstab` joins it with the
> `RootCause` decomposition over the `u.failed` pin set. Like
> `AttachStats` it is observational only — written by the attach
> path, never read by a routing decision, never serialized into
> `RouteDb`; the census merge is serial in `bad` order so it is
> thread-count independent.

If review judges the e6-drt.md touch out of scope for a
measurement ticket, drop it — `docs/results.md` alone satisfies
the spec; the paragraph is proposed for E0 rule 8 parity, not
required.

## 3. Test doc comments

`test_unrouted_probe_gcd`/`test_unrouted_probe_picorv32` comments
that discuss the `neg_attach_stub` residue gain one sentence
pointing at the census join (e.g. "the attach-refusal census
(`AttachCensus` + `attach_crosstab`) attributes each such pin's
real-run refusal — `docs/results.md`"). No literal changes beyond
the new census asserts.
