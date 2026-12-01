# e7-magic-bbox — Magic region reference artifact

The golden `<d>.drc.reference.json` stores only counts. Region-level
comparison needs Magic's actual `drc listall` bboxes, committed and
reproducible — so `generate_drc_ref.sh` step E gains a second output:
`<design>.drc.regions.json`. The golden itself is **not modified**
(verified byte-identical after regen — see steps.md).

## Why a sidecar, not golden fields

- Acceptance: "Finding-level gate and goldens unchanged."
- `magic_per_rule`/`magic_total` semantics are already pinned and
  asserted by `test_subset_gate_matches_golden`; adding fields would
  churn a verified artifact for data the finding-level gate never
  reads.
- A separate file keeps the region surface independently
  reviewable and small (filtered — see below).

Rejected alternative: parsing the gitignored `runs/drc/*.log`
transcripts at test time. Those logs are regenerable scratch, not a
committed reference surface — E0 rules 1–2 require reference values
to come from a committed script run as written.

## Units

`drc listall` bbox coordinates are Magic internal units (lambda
grid). Conversion to DEF DBU is **×5**, established empirically in
`docs/results.md` (DRT entries: "flat-`drc listall why` bboxes ×5 =
DEF DBU") and re-verified geometrically against the met2 probe
(segment at DEF x=10520 → Magic bbox x≈2062–2112; ×5 lands the
error region adjacent to the wire pair as expected).

The factor is sky130-specific (lambda 0.005 µm vs DEF
`UNITS DISTANCE MICRONS 1000` → 1 DBU = 1 nm). Step E records it
explicitly in the artifact and asserts plausibility (all converted
coordinates integral and within a generous bound derived from the
DEF's own coordinate range — catches a wrong-factor class of bug,
not a precision issue). The artifact carries
`"magic_unit_to_dbu": 5` so the conversion is data, not a code
constant buried in a parser.

## Artifact schema

`tests/designs/<design>/<design>.drc.regions.json`:

```json
{
  "design": "gcd",
  "image": "ghcr.io/librelane/librelane:3.0.16",
  "input_def": "tests/designs/gcd/gcd.routed.def",
  "magic_unit_to_dbu": 5,
  "clean": {
    "<rendered why>": [[x1, y1, x2, y2], ...]
  },
  "sanity_control": {
    "<rendered why>": [[x1, y1, x2, y2], ...]
  },
  "filtered_to": "lef_expressible rule ids (first_paren_id of golden magic_rules_checked.names classified lef_expressible)"
}
```

- Keys are the **verbatim rendered `why` strings** — same surface
  `magic_per_rule` uses; the Rust side joins via `first_paren_id`,
  identical attribution to `magic_deltas`.
- Values are bbox lists in **DBU** (Magic units ×5, integer-exact).
- A run section contains only whys whose `first_paren_id` is an
  implemented (`lef_expressible`) rule id **and** that have ≥1
  fragment. On clean designs every implemented rule is absent →
  `"clean": {}` — the explicit empty object is the evidence, not an
  omission.
- Expected content today: `sanity_control` holds only
  `"Metal2 spacing < 0.14um (met2.2)"` with its 3 fragments per
  design; everything else empty. (`magic_only` nwell regions stay
  count-only in the golden — outside the checker's claim boundary.)

## Script changes (`generate_drc_ref.sh`)

Step E's `parse_magic` currently counts `{-?\d+ -?\d+ -?\d+ -?\d+}`
matches inside each bbox-list item and discards coordinates. Extend
it to retain them:

1. `parse_magic` also returns `why_regions: {why: [[x1,y1,x2,y2],...]}`
   in Magic units (raw — no conversion inside the parser).
2. After `classification` is computed, build
   `impl_ids = {first_paren_id(name) for name in names if
   classification[name] == "lef_expressible"}` — a small Python
   replica of `report::first_paren_id` (last `(...)`, first
   alphanumeric/`.` token). This derives the implemented-id set from
   the golden's own taxonomy, not a hardcoded list.
3. `first_paren_id(why)` for each observed why; keep whys whose id
   ∈ `impl_ids`. A why matching *no* implemented id is skipped
   silently only when it is `magic_only`-classified territory —
   the filter is by id, and ids are unique to the join, so a
   `lef_expressible`-classified name whose id never appears is
   simply absent (zero regions), which is correct.
   Composite-paren caveat (`met4.3`/`met5.3` shared with `magic_only`
   MiM names) is inherited from the `magic_deltas` join — documented
   in `docs/e7-drc.md`, not re-solved here.
4. Convert ×`magic_unit_to_dbu` (5), assert integrality and a
   plausible coordinate bound, emit both run sections, write the
   artifact next to the golden.
5. Header comment gains a paragraph documenting the new artifact
   and the ×5 provenance.

The step-E `out` dict (golden content) is **untouched** — regen must
leave `git diff` on `*.drc.reference.json` empty.

## Regeneration procedure

```
# gcd — self-contained (~22 s + DRT regen inside the pinned image)
tests/designs/generate_drc_ref.sh gcd tests/designs/gcd/gcd.routed.def

# picorv32 — needs the gitignored routed DEF; copy from the main
# checkout once (it is a generated artifact, ~generated by
# tests/designs/picorv32/generate_ref.sh step 5b):
cp /Users/q0tzly/dev/github.com/grus-systems/grus-eda/tests/designs/picorv32/picorv32.routed.def \
   tests/designs/picorv32/picorv32.routed.def
tests/designs/generate_drc_ref.sh picorv32 tests/designs/picorv32/picorv32.routed.def
```

(Implementer: use the actual main-checkout path on this machine —
`git worktree list` shows it. The DEF is gitignored; copying it into
the worktree is the same class of seeding `worktree_seed` already
does for other generated inputs.)

Post-regen checks (steps.md): `git status` shows only the two new
`*.drc.regions.json` files; `git diff` on both
`*.drc.reference.json` is empty; artifact fragment counts equal the
golden's `sanity_control.magic_per_rule` values.

## What the artifact deliberately does not carry

- `magic_only` region geometry — count-only stays in the golden;
  the checker claims only `lef_expressible`.
- `magic_total`-equivalent merged regions — that number remains a
  transcript-derived count in the golden; our merge of the
  (filtered) fragments is a derived view, kept in the test/docs
  layer, not re-asserted as reference data.
- Per-region member polygons — Magic gives bboxes only; polygon
  fidelity is unrecoverable and out of scope.
