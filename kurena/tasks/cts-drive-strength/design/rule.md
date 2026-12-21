# cts-drive-strength — Selection rule

Replaces the interior half of `pick_buffer`
(`crates/grus-eda-core/src/cts/tree.rs`) with a two-gate rule:
capacitance coverage (unchanged) **plus** a wire-severity gate that
admits `root_buf` into the candidate ladder. Everything else — group
formation, seeds, legalization, balancing, repair — is untouched.

## Inputs already available at the call site

`pick_buffer(group, db, tech, lib, buf_list, c_pf_per_um)` is called
inside `run_cts`'s level loop with:

- `group: &[(PinId, (i32, i32))]` — member pins and their dbu
  positions (sink pins at level 0, child-buffer input pins above).
- `db.pin_lib_pins` → `lib.pins[lp].cap_nom` — per-member pin caps
  (0.0 for unmapped pins, the existing `c_est` rule).
- `tech.dbu_per_micron`, `lib` cell `max_cap` lookup (existing).
- `WireRc::from_layer(tech, &cfg.wire_layer)` — `run_cts` already
  computes this at line ~1146 and keeps only `.c_pf_per_um`; pass the
  whole `WireRc` instead (adds `r_kohm_per_um`, no new dependency).

`cfg.root_buf` is not currently passed — add it (or its resolved
`MacroId`; see return type below).

## Wire severity

For a group of `n` members, define the mean per-branch Elmore delay
of the segment the buffer would drive:

```text
cx = (Σ x_i as i64 / n as i64) as i32     // identical expression to the
cy = (Σ y_i as i64 / n as i64) as i32     // seed centroid in run_cts
d_i_um   = (|cx − x_i| + |cy − y_i|) / dbu_per_micron      // per member
c_i_pf   = member pin cap_nom (0.0 unmapped — same rule as c_est)
tau_i_ns = r_kohm_per_um · d_i_um · (c_pf_per_um · d_i_um / 2 + c_i_pf)

tau_wire_ns = (Σ tau_i_ns) / n            // mean, ns
```

Units check: `kΩ/µm · µm · (pF/µm · µm + pF) = kΩ·pF = ns` — the same
unit convention `WireRc` and the parasitics code already use.

This is the standard uniform-RC Elmore term for one branch: wire
resistance `r′·d` charging the branch's own distributed cap `c′·d`
(half-effective at the far end) plus the member's pin cap. Mean over
members (not max, not stdev): `partition` produces spatially coherent
groups, so member distances are similar and the mean is the typical
per-load wire delay; a max would let one outlier branch flip the
decision noisily.

Factor it as a pure helper so it is unit-testable without a
`DesignDb`:

```rust
pub(super) fn group_wire_tau_ns(
    members: &[(i32, i32, f32)],   // (x_dbu, y_dbu, pin cap pF)
    rc: WireRc,
    dbu_per_micron: i32,          // tech.dbu_per_micron is i32
) -> f32
```

The helper computes the centroid itself with the identical
`(Σ as i64 / n as i64) as i32` expression `run_cts` uses for the
seed — one definition of "group center" for both consumers.
`pick_buffer` builds the triple list in its existing member loop
(positions + `cap_nom` already iterated for `c_est`) and calls it.
Empty groups cannot occur (`partition` returns non-empty groups only);
guard `n == 0 → 0.0` anyway for totality.

## Threshold

```rust
/// Mean-branch Elmore severity (ns) above which `root_buf` joins the
/// interior candidate ladder — calibrated on the jpeg/picorv32/gcd
/// severity histograms in docs/results.md (cts-drive-strength).
const WIRE_UPGRADE_TAU_NS: f32 = <calibrated>;
```

Lives beside `pick_buffer` with the other sizing constants. **The
value is not chosen in this document** — `measurement.md` specifies
the calibration procedure and the candidate band (~0.05–0.5 ps based
on probe-geometry estimates; final value from the measured
construction-time histogram). It must be a named const, not a config
knob: like `BALANCE_*`/`REPAIR_*`, it is an engine tuning constant.

## Candidate admission and pick

```text
if tau_wire_ns > WIRE_UPGRADE_TAU_NS:
    candidates = dedup_by_name([root_buf] ++ buf_list)   // first wins
else:
    candidates = buf_list

pick = first candidate whose output-pin Liberty max_cap >= c_est
fallback = candidates[0]                                // strongest admitted
```

- `c_est` is **unchanged**: Σ `cap_nom` + `c_pf_per_um` × bbox
  half-perimeter. The wire-severity gate is additive, not a
  replacement — capacitance coverage still constrains every pick.
- With the gate open, `root_buf` sits first in strength order (the
  §2.8 convention: `root_buf` strongest, then `buf_list` order), so a
  covered group picks clkbuf_16 outright — the intended "long wire →
  strong drive" outcome. `buf_list`'s weaker entries still serve
  cap-overflow cases above `root_buf`'s `max_cap`, and the fallback
  becomes the strongest *admitted* member (previously always
  `buf_list[0]` = clkbuf_8).
- Dedup by macro name, first occurrence wins: a config that repeats
  `root_buf` inside `buf_list`, or sets `root_buf == buf_list[0]`,
  cannot double-evaluate or reorder.
- Inherited assumption (documented, not re-validated): `root_buf` is
  the strongest configured member. `balance_clock_trees` already
  assumes this for its strength ordering; a config violating it was
  already broken there.

## Signature and call-site changes

```rust
pub(super) fn pick_buffer(
    group: &[(PinId, (i32, i32))],
    db: &DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    buf_list: &[String],
    root_buf: &str,
    rc: WireRc,
) -> MacroId
```

- Return `MacroId`, not `String`: `run_cts` currently maps the
  returned name back through `buf_list.iter().position(..)` —
  `tree_macros[...].expect("pick_buffer returns a buf_list entry")`.
  A `root_buf` pick would panic that lookup. Resolving
  name → `tech.macro_by_name` inside `pick_buffer` (every name is
  pre-validated in `run_cts`'s macro loop, so `.expect` on the
  invariant is honest) lets the call site use the id directly.
- `run_cts`: `let wire_rc = WireRc::from_layer(...)` (keep the whole
  struct, drop the `.c_pf_per_um` projection); call site becomes
  `pick_buffer(g, db, tech, lib, &cfg.buf_list, &cfg.root_buf, wire_rc)`
  for non-top groups, `root_macro` for top. The `tree_macros` slice
  and the `position()` lookup are deleted; the `macro_ids`
  validation loop is unchanged (`root_macro = *macro_ids.last()`).
- `pub(super)` visibility: the cts tests live in `cts::tests`
  (`mod.rs`) and call `pub(super)` tree items directly — same
  precedent as `is_dummy_cell`, `plan_dummies`, `repair_key`.

## Pipeline interactions (verify, don't assume)

- **§2.8 `balance_clock_trees`**: strength order is
  `[root_buf] ++ buf_list`; an interior clkbuf_16 is position 0 →
  never a down-target (the pass only up-targets anyway). clkbuf_8
  buffers keep their one-step path to clkbuf_16. Adopt-if-better
  protects the spread either way.
- **§2.9 `repair_clock_levels`**: dummy candidates and `outputCap`
  pin-cap sums are unaffected; clkbuf_16 buffers satisfy
  `buffer_shape`/`is_dummy_cell` predicates identically (same LEF
  template family).
- **Legalization**: `clkbuf_*` share one LEF template; site
  height/width may differ between strengths, so legalized positions —
  and therefore `avg_sink_wirelength_um`/HPWL census values — can
  shift slightly even where the macro pick is unchanged. Expected;
  recorded in the results entry.
- **Census**: `tree_buffers` may now show interior `clkbuf_16`;
  `cts_buf_list`/`cts_root_buf` echoes unchanged; no schema change.
- **Determinism**: the decision is pure f32 arithmetic over
  integer-derived inputs, iterated in `partition` order (already
  deterministic); no map iteration enters the pick. Byte-determinism
  is re-verified, not assumed.

## Rejected alternatives

- **Always admit `root_buf`** → every interior buffer clkbuf_16
  whenever cap covers: not wire-aware, violates the spec, and
  discards the capacitance ladder's meaning.
- **Severity = max or stdev of branch taus** → outlier-sensitive;
  groups are spatially coherent so mean is the stable statistic.
- **Severity on bbox/HPWL instead of centroid branches** → the
  half-perimeter already feeds `c_est`; the centroid-branch model
  uses actual member distances, matching what the seed position will
  approximate after legalization.
- **New `CtsConfig`/CLI knob for the threshold or upgrade member** →
  tuning consts (`BALANCE_*`, `REPAIR_*`) are not config surface;
  `root_buf` reuse adds zero flags.
- **Depth/level-conditioned rules** (e.g., "upgrade only non-leaf") →
  spec requires geometry-driven selection; level is a proxy the
  geometry already explains.

## Implementation note (post-measurement correction)

The single `WIRE_UPGRADE_TAU_NS` threshold sketched above was replaced
by two level-aware thresholds after the probe iteration record
(docs/results/2026-12.md, cts-drive-strength): a uniform mid-range
threshold produced *mixed* leaf strengths (jpeg leaf level split
clkbuf_16/clkbuf_8) which measurably hurt — stdev regressed below
baseline and dummy repair over-inserted. The shipped rule keeps the
severity gate but dispatches on construction level: leaf groups take a
minimal 0.01 ps floor (`LEAF_UPGRADE_TAU_NS` — admits every leaf group
with real wire load, giving uniform strong drive) and trunk groups keep
the calibrated 0.15 ps discrimination (`TRUNK_UPGRADE_TAU_NS`). `level`
is already tracked in `run_cts`'s construction loop; `pick_buffer`
takes the resolved threshold as a parameter, staying level-agnostic and
threshold-explicit in tests. Everything else in this document — the
severity formula, candidacy, dedup, `MacroId` return — shipped as
written.
