# placement-rc-model — design revision 2 (bookkeeping-only)

The first implementation landed (commits `5fb1871`, `44c4364`,
`61fe8f6`, `cba74b5`; v0.18.29) and the human review rejected it on
three bookkeeping items — **no re-measurement**. All measurement
numbers, model constants (`{1.4, 3e-5}`), goldens, probe harnesses
and census JSON stay exactly as committed. This file is the
authoritative spec for the revision; `docs.md`, `tests.md`,
`model.md` and `steps.md` carry matching amendments.

Review memo, verbatim scope: "Update docs/results.md monthly index …
Fix the stale comment in test_placement_vs_spef_sta_agree …
pd_check_failed_nets semantic edge … either fix or document why the
counting is acceptable — implementer discretion."

## Item 1 — `docs/results.md` monthly index

The shard entry exists (`docs/results/2026-12.md:14015`, dated
2026-12-23) but `docs/results.md` was not updated in the same commit,
violating the index rule ("Update the month entry count and the
latest-entry list below in the same commit"). Two edits:

- Month table (`docs/results.md:16`): `| 2026-12 | 112 |` → `113`.
  Verify with `rg -c "^#{2,3} 2026-" docs/results/2026-12.md` (now
  prints 113).
- Latest-entry list: prepend one bullet **above** the current top
  entry (2026-12-22 guide-rc-model), using the shard heading verbatim
  including its 2026-12-23 date — do not "correct" the date:

  ```
  - 2026-12-23 — placement-rc-model: placement-parasitics cap model recalibrated to routed extraction — class-total cap ratio gcd 1.90→1.00, picorv32 2.17→1.13, jpeg-ours 1.95→1.05; STA slack delta gcd 151→9 ps, picorv32 1396→261 ps (v0.18.29) ([`results/2026-12.md`](results/2026-12.md))
  ```

No new shard entry is written for this revision — it records no new
measurement.

## Item 2 — stale pre-calibration comments/docs

Named by review: the doc comment on `test_placement_vs_spef_sta_agree`
(`crates/grus-eda-core/src/sta/analysis/tests.rs:575-584`). Its tail
clause — "which is what licenses `AES_PLACEMENT`/`IBEX_PLACEMENT`
sharing the SPEF tolerances" — is false: `AES_PLACEMENT` (:250) and
`IBEX_PLACEMENT` (:273) are now independent `Tol` structs measured
against the `placement_rc` golden on 2026-12-23. Rewrite so the
comment states what the test actually proves under `NEUTRAL`: our STA
engine on PD trees ≡ SPEF readback (tree/engine equivalence), while
the `*_PLACEMENT` OpenSTA tolerances are independently re-pinned —
per-net Elmore alone cannot show path accumulation.

Same-class staleness found while planning — fix in the same commit
(AGENTS.md §7.8, docs must match code):

- `test_aes_placement_rc_matches_opensta` doc comment
  (`analysis/tests.rs:511-514`): "`AES_PLACEMENT` therefore uses
  `AES_SPEF`'s tolerance" — false; cite the measured re-pin instead.
- `test_ibex_placement_rc_matches_opensta` doc comment
  (`analysis/tests.rs:561-564`): "`IBEX_PLACEMENT` therefore uses
  `IBEX_SPEF`'s tolerance" — false; same fix.
- `test_jpeg_placement_rc_matches_opensta` doc comment
  (`analysis/tests.rs:530-533`): "the residual is identical to
  `placed_spef`'s" — false under `CALIBRATED` (our caps intentionally
  differ from OpenROAD's estimate). The `#[ignore]` rationale
  (OpenSTA #582 out-of-table extrapolation) still stands; the wording
  must carry the calibrated-divergence caveat.
- `test_gcd_placement_rc_matches_opensta` inline comment
  (`analysis/tests.rs:440-442`): "within 1% or 5 ps … slews 3%"
  describes the pre-calibration bands; `GCD_PLACEMENT` is now
  `{arr 0.4 ns, slack 0.35 ns, slew 0.5}` — restate from the `Tol`
  doc.
- `docs/e3-sta.md` Section 4 status table rows (:518, :524-527, :530):
  - :518 gcd placement RC "arrival 2%, slew 5% (Steiner, E3.4)" →
    the measured `GCD_PLACEMENT` bands.
  - :524 picorv32 "(arr 3%, slack 0.2 ns, slew 20%, TNS 10%)" → the
    measured `PICORV32_PLACEMENT` bands.
  - :525 aes "`AES_PLACEMENT = AES_SPEF`" and :526 ibex
    "`IBEX_PLACEMENT = IBEX_SPEF`, same reasoning" → independent
    re-pinned tols; the "PD parasitics ≡ SPEF readback" evidence now
    lives in `test_placement_vs_spef_sta_agree` under `NEUTRAL`.
  - :527 jpeg "residual identical to `placed_spef`" → calibrated
    divergence + retained #582 rationale.
  - :530 "licenses the shared SPEF tolerances" → tree-equivalence
    evidence only; tolerances independently measured.

  Keep the table's existing style (status column, terse tolerance
  column); pull every number from the `Tol` doc comments — do not
  invent new measurements.

## Item 3 — `pd_check_failed_nets` semantic edge

**The edge.** Pre-refactor, the segment builder F ran inside
`build_net_tree` *after* the `net_driver` + ≥2-pin gates, so
`check_passed` was evaluated only for nets that produce a tree. The
two-pass refactor moved F into pass 1 (`placement_net_work`,
`parasitics.rs:360-382`), which runs it for **every ≥2-pin net —
including driverless nets** (required: their wire feeds
`PlacementDensity`). The `check_passed` wrapper in
`estimate_placement_parasitics` (`parasitics.rs:389-403`) now counts
failures on driverless nets too, whose PD tree `build_net_tree`
rejects at `net_driver(net)?` — no tree is ever used, contradicting
the field doc ("we still use the PD tree",
`parasitics.rs:143-147`) and the `pdr.rs:8-11` module doc (failures
mark "where our tree would differ from OpenROAD's FLUTE fallback" —
a driverless net has no tree on either side). Dormant today (0 on
all five public designs) but the count would over-warn via
`main.rs:1574-1581`.

**Chosen fix — restore exact pre-refactor counting** (count
`!check_passed` only for nets with `net_driver().is_some()`, i.e. the
nets that produce a tree). Do NOT widen the `F` signature to surface
`check_passed` — that touches every A/B call site for a dormant
counter.

Concretely:

1. Extract the post-`works` tail of
   `estimate_placement_parasitics_with_tree_model`
   (`parasitics.rs:454-484`: density build → pass 2 →
   `NetParasitics` assembly) into a shared helper, e.g.
   `placement_parasitics_from_works(design, tech, rc, works, model)`.
2. Extract the `<512`-serial / `into_par_iter` dispatch (currently
   written twice in that function) into a small `map_net_indices`
   helper — the shipped path needs a third copy otherwise.
3. `estimate_placement_parasitics` builds `works` itself via a
   dedicated `placement_net_work_pd`: `net_pins >= 2` → `pin_pts` →
   `build_pd_tree_for_points(&pin_pts)` directly (the flag does not
   survive the `Fn(&[Pt]) -> Vec<(Pt,Pt)>` boundary) →
   `if design.net_driver(net).is_some() && !tree.check_passed`
   increments the counter → `NetWork { pin_pts, segments:
   tree.segments }`. Then the shared tail + set
   `pd_check_failed_nets`.
4. `estimate_placement_parasitics_with_tree_model` keeps the
   generic-F pass 1 (`placement_net_work`) unchanged for the A/B
   measurement tests; `pd_check_failed_nets` stays 0 there — update
   the field doc to say the generic path leaves it 0 because injected
   segment builders do not surface `check_passed`.
5. Update the `pd_check_failed_nets` field doc: the count covers only
   nets that produce a tree; driverless nets' PD segments still feed
   the density field but their check status is not counted because no
   tree is used.

Cost: one extra `net_driver` lookup per ≥2-pin net (array read) and
the same single PD build per net as today — no hot-path regression.
`estimate_placement_parasitics_with_tree` (`#[cfg(test)]`, rsmt
builders) and the `analysis/tests.rs:609` NEUTRAL call are untouched.

If the implementer judges the refactor disproportionate, the
fallback the memo allows is documenting the over-count on the field
— but the fix above is ~40 lines and restores the documented
semantics exactly, so it is the specified path.

## Version bump

`crates/grus-eda-core` behavior changes (counter semantics) →
`[workspace.package] version` patch bump `0.18.29 → 0.18.30` in the
same commit, per AGENTS.md §5 / repo versioning rules. `Cargo.lock`
version field syncs as usual.

## Files

Expected touch set for this revision (repo-relative):

- `docs/results.md` — month count + latest-entry bullet.
- `crates/grus-eda-core/src/sta/analysis/tests.rs` — doc-comment
  corrections only.
- `docs/e3-sta.md` — Section 4 status-table rows only.
- `crates/grus-eda-core/src/sta/parasitics.rs` — `pd_check_failed_nets`
  counting fix + field doc.
- `Cargo.toml` — patch bump.
- `Cargo.lock` — version sync.

Explicitly untouched: `docs/results/2026-12.md` (shard entry stays
verbatim), all goldens, `tests/designs/emit_*.py`, census JSON,
`tests/designs/*.sh`, model constants, measurement scripts.

## Verify

- `cargo test --workspace --profile verify` and the clippy lane —
  comment/doc edits must not break anything; the counter fix keeps
  `pd_check_failed_nets == 0` on all public designs (assertable via
  the existing warning path staying silent).
- `git diff` review: only the files above; no golden or census churn.
- Determinism is unaffected (no numeric path changes — the counter is
  a diagnostic, not an input to caps).
