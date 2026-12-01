# Docs — `results.md` entry and `e3-sta.md` touchpoints

## `docs/results.md` — one dated entry

Format per recent entries (`### YYYY-MM-DD — sta-spef-coverage: …`).
Required content, mapped to acceptance:

1. **Construct census table** (`census.md` schema): one row per
   `.spef` under `tests/designs/`, marking git-tracked vs generated;
   the text-pass commands used, verbatim (E0 lesson 9 — "say what you
   ran"). Include the "other sections" column showing `*FREQ`/
   `*SCALE_*`/hierarchy-`/` all absent, and `*L_UNIT` present-but-
   unused.
2. **Parse smoke table**: per-file `Ok`/ms/nets/caps/res — the smoke
   test's printed output pasted or summarized; state the discovery
   semantics (6 tracked hard-required + all present generated files;
   `*/runs/*` absent on CI by design).
3. **Coupling verification**: the spot-check numbers —
   `picorv32.rcx.spef:3181` clk→`_01567_:285` half `0.000129859` in
   `_01567_`'s caps; `alu_out[0]`/`clk:14782` full-value dead-node
   entry; invariant-sweep totals (155,122 placed / 79,757 cross-net /
   0 unowned on picorv32; 3,544 / 1,851 / 0 on gcd); and the
   double-listing observation (each coupling appears under both nets'
   blocks → victim accumulates `v` via two halves; victim net also
   carries foreign first-node caps as dead islands).
4. **Reader changes**: F1 landed or not; any F6 fix with its
   prove-it-red record; named residuals F2–F5.
5. **Regression evidence**: `cargo test --workspace --profile
   verify` green; clippy `-D warnings` clean; SPEF gate tests named
   (`parses_the_gcd_routed_rcx_spef`, `test_*_routed_spef_present`,
   `test_spef_parasitics_accepts_openroad_guide_spef`, the
   `analysis.rs` OpenSTA comparisons) — values unchanged.
6. **What ran vs untested**: jpeg parse-only (STA residual named);
   `*/runs/*` SPEFs covered locally, absent on CI — say so.

## `docs/e3-sta.md` — conditional

Section "Step E3.3: SPEF Reader and DMP Driver Model" (lines ~318–333)
describes the reader's subset. Touch it **only if** reader behavior
changes (F1 mid-file `*D_NET` bail is malformed-input only — the
doc's "*D_NET without *END" semantics arguably already imply it;
add half a sentence only if F1 lands). If no reader change lands,
leave `e3-sta.md` untouched — the census lives in `results.md`.

## `docs/status.md` — no change expected

SPEF gates already recorded; this task adds coverage evidence, not a
stage status change. Skip unless a reader fix alters documented
behavior.

## Version

`[workspace.package] version` in root `Cargo.toml`: bump `patch`
(0.17.1 → 0.17.2) **iff** `crates/grus-eda-core/src/` changes (F1).
Tests/docs-only outcome → no bump (AGENTS §5 ties bumps to functional
change; a tests-only commit has none). If F1 lands it rides the same
commit as the fix.
