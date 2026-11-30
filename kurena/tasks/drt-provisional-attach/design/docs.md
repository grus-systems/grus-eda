# docs — documentation updates (rev 2, post-review)

Rev-1 miss to not repeat: `docs.md` listed five `e6-drt.md`
§7 bullets; the implementation landed two (attach-paragraph
rewrite, Mechanism B paragraph) and silently dropped three. This
revision enumerates every requested edit with its current file
state so the checklist is *verified*, not assumed. All
`docs/results.md` edits land **in the existing 2026-11-30 entry**
(unmerged branch — revise in place, do not append).

## `docs/results.md` — precise-claim revision (MEDIUM fix)

The entry's current wording overclaims. `iter_prov` bit-identity
+ byte-identical route digests prove **no provisional attach
reached commit** — nothing more. Pool-then-`Reject` and
clean-candidate-wins both leave zero commit trace.

**Headline paragraph** — current text:

> "...which means **zero provisional attaches reached commit**:
> the foreign-`Net`/`Pin`-only attach-candidate population is
> empty in practice on these designs. The `neg_attach_stub`
> residue is therefore *not* explained by a missing attach
> soft-pass; its pins' attach refusals resolve identically to the
> pre-change path — immovable (`Obs`/`ObsPin`) skips, gate-off
> skips, clean-candidate wins, or `close_self_spacing` `Reject`
> exhaustion (the named §3.2 fill-level edge case; not separately
> instrumented — named residual)."

Replace with (fill `[gcd]`/`[picorv32]` from the step-2 census —
each is the summed `foreign_pooled`/`prov_painted`/
`prov_rejected`/`prov_committed` over soft iters):

> "...which means **zero provisional attaches reached commit** on
> either design. That bounds only the commit side: a candidate
> pooled provisionally and then outscored by a clean one, or
> painted and `Reject`-consumed at `close_self_spacing`, leaves
> no trace in `RouteDb`. The attach census added in this revision
> (`GRUS_DRT_TIMING` `drt: attach` lines — `AttachStats`,
> observational only) measures the pool side: gcd
> `foreign_pooled=[…] prov_painted=[…] prov_rejected=[…]
> prov_committed=0`; picorv32 `foreign_pooled=[…] …
> prov_committed=0`. [Branch on the numbers — pick exactly one:]
> - all `foreign_pooled == 0` ⇒ the foreign-only attach-candidate
>   class never arises on these designs — Mechanism B is inert
>   *because the population is empty* (now measured, not assumed);
> - `foreign_pooled > 0`, `prov_painted == 0` ⇒ foreign-only
>   candidates pool but cleans always win;
> - `prov_painted > 0`, `prov_rejected > 0` ⇒ pool-then-`Reject`
>   confirmed — Mechanism B fires and dies at the §3.2 fill-level
>   edge case, which is the `neg_attach_stub` residue mechanism.
> `prov_committed == 0` on both designs is the required
> cross-check: a committed provisional attach must move `iter_prov`
> (the §3.3 invariant), and `iter_prov` is bit-identical —
> nonzero `prov_committed` here would be an invariant violation,
> not a wording problem."

Also add one line naming the instrumentation itself (what the
counters count — events, not distinct candidates; gate-scoped;
`GRUS_DRT_TIMING`-gated emission) so the entry stands alone.

**Per-design tables** — add a row or footnote line per design:
`attach census (soft iters, summed): foreign_pooled=…
prov_painted=… prov_rejected=… prov_committed=…`.

**Residuals paragraph** — the sentence "whether foreign-only
attach candidates arise and die at `close_self_spacing` `Reject`
… versus never pooling is not separately instrumented; a
`DRT_DEBUG`-style counter or a denser design would be needed to
distinguish" is now stale. Replace with the measured verdict
(one of the three branches above) and keep the carried
follow-ups (`neg_attach_port` = 0, §3.4 wave steering,
fill-level edge case if `prov_rejected > 0`).

**"What ran" paragraph** — append the new legs actually run this
revision: `GRUS_DRT_TIMING=1` census legs (gcd verify-profile,
picorv32 release `--ignored`), the prove-it-red flip for the
ordering pin, golden re-check with empty diff. Keep the honest
"what ran vs. not" style — the picorv32 *probe* leg was NOT
re-run (justify: probe occupancy has no `Net`/`Pin` marks ⇒
counters structurally 0; route digest unchanged ⇒ decomposition
stands).

## `crates/grus-eda-core/tests/drt.rs` — comment fix (MEDIUM)

`test_unrouted_probe_picorv32` doc comment, current claim:
"`drt-provisional-attach` measured the identical decomposition
before/after (route digest unchanged — the foreign-only-blocked
attach candidate set is empty on this design, `docs/results.md`)."

Replace the parenthetical with the precise claim + measured
numbers (template in `tests.md` §3): **no provisional attach
committed**; attach census `foreign_pooled=… prov_painted=…
prov_rejected=… prov_committed=0`; whether foreign-only
candidates were pooled is what the counters measure. Literals
and asserts unchanged.

## `docs/e6-drt.md` §7 — the three missing updates (LOW)

Rev-1 `docs.md` requested five bullets; two landed (attach
paragraph ~L496–504, Mechanism B paragraph ~L740–776). These
three did not — add them, then re-verify ALL five bullets against
the file:

1. **Constants table** (~L572–580, after the `MAX_ITERS` row /
   before "The preferred axis" paragraph): the table enumerates
   per-mechanism knobs and Mechanism B adds none — add a note
   sentence: attach-candidate scoring reuses `OCC_PENALTY`,
   `HIST_STEP`, `RES_HIST_STEP` via the same
   `(OCC_PENALTY + hist·HIST_STEP)·k_foreign +
   RES_HIST_STEP·Σcells` formula; no new constants.
2. **Probe paragraph** (~L825–867): extend the existing
   parenthetical "no negotiable marks exist in the probe
   occupancy, so hard-vs-soft is moot and `Obs`/`ObsPin` walls
   block in every mode" with the attach consequence: "with no
   `Net`/`Pin` marks `k_foreign` is always 0, provisional attach
   never engages, and probe `route_one_net` output is
   byte-identical — class-count movement reflects only the
   changed unrouted input set."
3. **Unrouted taxonomy** (~L810–815): the `Unattachable`
   parenthetical "(strict + projection attach empty)" predates
   pooling — narrow it per rev-1 `docs.md`: the meaning is now
   "no attach candidate cleared — strict + projection sets
   empty, or every pooled candidate immovably refused /
   gate-off foreign / `Reject`-exhausted". Keep it to one
   parenthetical; the Mechanism B paragraph carries the detail.

**Re-verification step (mandatory)**: after editing, walk the
rev-1 `docs.md` e6-drt.md bullet list (attach paragraph,
Mechanism B paragraph, constants table, probe paragraph,
unrouted taxonomy) and confirm each is visibly landed — cite the
line range in the commit message. The rev-1 failure was an
unverified checklist; do not repeat it.

## `docs/status.md`

The `v0.17.1` `drt-provisional-attach` header entry (L8) carries
the same overclaim in softer form: "zero provisional attaches
reached commit, so the `neg_attach_stub` residue is not a missing
attach soft-pass (**immovable/fill-level refusals dominate**…)".
The parenthetical asserts an unmeasured mechanism split —
`iter_prov`/digest identity cannot distinguish immovable skips
from pool-then-`Reject`. Revise that clause to the census
verdict: "zero provisional attaches committed on either design;
the attach census (`GRUS_DRT_TIMING` `drt: attach`) measures the
pool side — `foreign_pooled=… prov_painted=… prov_rejected=…
prov_committed=0` on gcd / picorv32 — [one-line branch verdict
per `docs/results.md`]". Keep "inert on both designs" only if
the census shows `foreign_pooled == 0`; otherwise say "committed-
inert". The mechanism description, gate, ordering, invariant,
and byte-identity pins are all still accurate; no structural
rewrite. The E6 table row (L35, "negotiation mechanisms A/B
landed, measured inert-to-opt-in so far") stays accurate —
verify only.

## `docs/e6-negotiation.md`

No change expected — the spec text is unchanged and the status
header already reads landed/partially-landed correctly. Verify
only.

## `Cargo.toml` / goldens

No version bump (unmerged branch; `v0.17.1` unshipped; diff is
observational — rationale in commit 1 body). Goldens: run
`generate_drt_ours.sh gcd` + `check_drt_ours.sh gcd` once as
proof-of-no-movement; expect empty `git diff` — record the run,
regenerate nothing unless it unexpectedly moves (which would be
a bug, not a re-pin).
