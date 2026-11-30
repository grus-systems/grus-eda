# e7-magic-bbox: bbox-level comparison vs Magic error regions

The E7 subset checker reports **findings** (per shape-pair /
per-rule instances) while Magic's `drc listall` merges violations
into **error regions** (bounding boxes per rule). `docs/status.md`
E7 row names this the next comparison step: "count units are
findings not merged error regions (bbox-level `drc listall`
compare is the next step)". Until the units match, the per-rule
counts vs `magic_per_rule` are compared as sets, not regions —
a finding-count delta can't distinguish "same violation split
differently" from "genuinely different violation".

## Scope

1. **Merge our findings into error regions.** Group findings
   per rule into spatially-connected regions (touching/overlapping
   bounding boxes merge — match Magic's merge semantics as
   closely as the data allows; document the exact rule used)
   and emit per-region records (rule, bbox, member findings).
2. **Compare against Magic `drc listall` output.** The
   reference pipeline (`generate_drc_ref.sh`, pinned LibreLane
   image) already produces Magic error regions — join ours to
   them per rule: region-count delta, bbox IoU/overlap
   statistics, and the named residual classes (regions Magic
   merges that we split, vice versa, genuine misses).
3. **Report honestly.** Per-rule table in `docs/results.md`:
   our region count vs Magic's, overlap fraction, unmatched
   regions with examples. This is a *comparison-depth*
   improvement — it may surface real checker bugs (findings we
   emit that Magic doesn't have regions for, or vice versa);
   those get named, not smoothed.
4. **Wire into the gate only where honest.** If region-level
   agreement is high, the per-rule gate can cite region counts;
   if not, the finding-level gate stays and the region delta
   is a named residual.

## Hard constraints

- Finding-level output and the existing 50-rule gate unchanged
  — region merging is additive reporting.
- Merge semantics documented precisely (connectivity rule,
  bbox inflation if any) so the comparison is reproducible.
- Determinism preserved; goldens unaffected unless a legit
  output move requires regen via committed scripts.

## Files

- `crates/grus-eda-core/src/drc/report.rs` (+ merge module)
- `crates/grus-eda-core/tests/` drc fixtures
- `docs/e7-drc.md`, `docs/results.md`, `docs/status.md` (E7 row)
