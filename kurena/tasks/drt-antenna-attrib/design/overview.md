# drt-antenna-attrib — overview

Attribute the 119-vs-19 antenna-violation gap before any fix is
attempted. `e7-antenna-refresh` (merged, `14af1a2`) measured the
ours-side antenna surface at the `v0.18.20` default-posture emit:
OpenROAD `check_antennas` on `picorv32.drt.ours.routed.def`
reports **119 net / 236 pin** violations and our `drc::antenna`
joins it **exactly** (119/119 per-net), while OpenROAD's own
routed DEF on the same design shows **19 / 19** — a ~6× net /
~12× pin exposure gap, all 119 violating nets *routed* (zero
overlap with the 1,814-net unrouted census or the 67 unguided
io nets).

This ticket is census-then-fix, the same pattern that closed the
DRT negotiation and N7 arcs: **Phase A decompose and name a
dominant mechanism (or record a diffuse residual); Phase B ships
one bounded fix only if Phase A names a mechanism AND a bounded
fix exists.** Otherwise measurement-only — no `crates/` change,
no version bump.

## Design doc map

- `decision.md` — **the pre-registered verdict gate** (written
  before any decomposition table is examined): net-level
  denominator (≥60 of 119), ordered mechanism classifier,
  hypothesis evaluation rules, Phase-B eligibility. Authoritative.
- `decomposition.md` — the violated-cell model + T1–T8 table
  spec + `antenna_decompose.py` contract the classifier consumes.
- `measurement.md` — probe legs, per-net join, cmp-clean
  protocol, docs surfaces.
- `probes.md` — artifact bootstrap: which committed/sibling
  artifacts are the measured DEFs, sha verification, fallback
  re-emit.
- `phase-b.md` — conditional fix: candidate boundedness
  assessment + invariants.
- `steps.md` — ordered work packages + commit plan.
- `docs.md` — `docs/` update spec.

## Measured state (verified on this worktree, 2026-12-09)

| surface | value | source |
|---|---|---|
| workspace version | `0.18.20` | `Cargo.toml` |
| ours DEF (`picorv32.drt.ours.routed.def`) | **absent here** (gitignored); sibling worktree `.kurena/wt/e7-antenna-refresh` holds the measured artifact, sha256 `cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8`, 5,380,125 B — == committed `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` | e7 run-record |
| ours DEF antenna | OpenROAD `check_antennas -verbose`: 119/236; full verbose log at `<e7-wt>/tests/designs/picorv32/runs/drt-ours/antenna.log`; our `drc::antenna` JSON at `…/grus_drc.picorv32.json` (exact join already proven 119/119) | e7 WP3/WP4 |
| OpenROAD DEF (`picorv32.routed.def`) | on disk, sha256_16 `9f5bf14bee45454a`, 7,021,765 B — == `picorv32.drc.reference.json` `input_def_sha_prefix`/`size`; **the golden's exact input, no regen needed** | verified this session |
| OpenROAD DEF antenna | 19/19; verbose log `tests/designs/picorv32/runs/drc/antenna.log` exists (gitignored, valid — DEF sha matches golden) | generate_drc_ref.sh step A |
| violated-layer histogram (committed `antenna_per_net`) | ours: met3=87, met2=31, met5=5, met4=3 layer-entries / 119 nets; OpenROAD: met1=11, met2=4, met3=4 / 19 nets | computed from committed JSONs |
| violated rule kind (planning peek — **not** the decomposition; the tool re-derives it) | every `(VIOLATED)` line observed is a **side-area** ratio — ours: met3×130, met2×85, met5×16, met4×6; OpenROAD: met1×11, met2×4, met3×4 | peek only |
| diode census (preview) | `sky130_fd_sc_hd__diode_2` is the only antenna diode in the cell LEF; zero `diode` in `picorv32.routed.def`, `picorv32.placed.def`, both gcd DEFs — ours DEF census is a formal T7 deliverable | grep this session |
| emit cost | `generate_drt_ours.sh picorv32` ≈ 12.6 min wall at v0.18.20 (`route_ms=713898`); only if the sibling artifact fails sha verification | e7 run-record |

Two structural facts constrain the hypothesis space (recorded
so the pre-registration is honest about what it prices):

1. **Side area, not gate area.** Every violated line seen is a
   *side-area* ratio (PSR/CSR family) — union perimeter ×
   thickness, a wire-shape property. The "wire-vs-gate area
   ratio" spec item therefore lands as side-area-ratio
   distributions plus the `actual × gate_area` perimeter proxy;
   PAR/CAR/CSR are still captured so no rule kind can hide.
2. **No diodes on either side (preview).** If T7 confirms
   OpenROAD's route also inserts zero, "missing diodes" cannot
   explain a *gap* — at most a shared residual.

## Verdict gate (pre-registered — decision.md §1)

- Denominator: **violating nets on the ours DEF (119)**;
  pins/cells/severity are secondary shares.
- Ordered classifier assigns each violating net ≤1 mechanism:
  `missing_diode` → `pin_access_paint` → `layer_choice` →
  `antenna_unaware_long_wire` → `unclassified_residual`.
- **Dominant** = one class ≥60 nets (>50% of 119); otherwise
  `diffuse` → measurement-only landing.
- All four spec hypotheses get numeric verdict lines
  (decision.md §2) regardless of the primary class.

## Phase B decision rule (decision.md §3, phase-b.md)

Ships only on `mechanism-named` AND a bounded site
(`drt/maze.rs` edge cost, `drt/emit.rs` post-pass, or a
narrowly-scoped violating-net re-route — ~50–150 lines,
deterministic, prove-red carried). Diode insertion is
pre-assessed **not bounded** (needs netlist+placement+route
machinery). Otherwise measurement-only: decomposition +
sharpened residual, no `crates/` change, no version bump.

## Risks / stop conditions

- Sibling artifacts missing/sha-mismatched AND re-emit cannot
  complete → ours-side leg pending with repro commands; never
  fabricate numbers.
- Re-emitted DEF sha ≠ `cc96fe38a035446d…` → route drift
  finding: stop (decision.md §5).
- Probe `cmp` divergence or decomposition integrity-anchor
  failure → determinism/drift finding: stop before committing
  tables.
- Phase B invariant breach (unrouted >1,814, lef_expressible
  > pins, join not exact, gcd red) → revert to
  measurement-only, record the failed arm.
- Docker/Colima or pinned image unavailable → pre-flight
  failure; report, do not substitute.

## Files

- `tests/designs/antenna_probe.sh` (new — minimal container `check_antennas -verbose` probe)
- `tests/designs/antenna_decompose.py` (new — decomposition tool + classifier)
- `tests/designs/picorv32/picorv32.drt.ours.routed.def` (gitignored — copied after sha check, or regenerated)
- `tests/designs/picorv32/runs/drt-antenna-attrib/` (gitignored probe/decomposition artifacts)
- `tests/designs/picorv32/picorv32.drt.ours.reference.json` (Phase B only — regenerated by `check_drt_ours.sh` if a fix ships)
- `docs/results.md`, `docs/e7-drc.md`, `docs/status.md`
- `kurena/tasks/drt-antenna-attrib/design/`
- Phase B only: `crates/grus-eda-core/src/drt/` (fix site TBD by verdict), `Cargo.toml` (version bump, same commit), `crates/grus-eda-core/tests/drt.rs` (pins only if they move)
