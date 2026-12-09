# drt-met1-hull-penalty — legs

Two legs: **L1** the bounded implementation site (Phase-A
working-tree patch), **L2** the arm sweep pipeline. All measured
numbers land in `run-record.md` with tool + command + sha
provenance.

## L1 — implementation site (Phase-A patch, working tree only)

The site reuses the existing `HullMask` band index and `PinCover`
own-pin map — no parallel structure (spec requirement). Three
postures fall out of one knob: `masked` (flag absent), `open`
(`0`), `priced-K` (`K>0`).

### L1.1 `graph.rs` — `HullMask` gains a priced-layer query

- New predicate beside `hull_masked_layer`/`hull_host_open_layer`:
  `hull_penalty_layer(tech, l) -> bool` = `"met1"` only. li1 is
  never priced (it stays hard-masked); met2+ are never priced
  (never masked, no hull-interior problem).
- `HullMask` gains `priced: Vec<bool>` = `hull_penalty_layer` per
  layer, populated in `new()`.
- `HullMask::unmask_layer(&mut self, l: usize)` — sets
  `masked[l] = false`. Needed only so Phase A can lift met1's mask
  under the flag while `hull_masked_layer` itself stays
  `{li1, met1}` (flag-off inertness). `open[]` needs no change —
  `masked[l]=false` short-circuits every legality query.
- `HullMask::seg_priced(&self, cover, l, x1,y1,x2,y2) -> bool` —
  the penalty counterpart of `seg_allowed`, same band-scan shape:
  - early-out `false` unless `!masked[l] && priced[l]` — masked
    met1 (flag-off), li1, and met2+ all answer `false` at once;
  - for every hull the segment intersects (same conservative
    edge-inclusive intersection test as `seg_allowed` — a
    boundary touch counts, matching mask semantics), return `true`
    on the first hull whose cell is **foreign**:
    `cover.get(&cell).is_none()`;
  - host hulls (cell has own-pin cover) are exempt — own access
    region stays cheap, matching `hull_host_open_layer` intent.
  - flat per-edge semantics live in `edge_cost`, not here: this
    answers "does this segment transit foreign hull interior".

### L1.2 `maze.rs` — surcharge in `edge_cost` + plumbing

- `MazeConfig` gains `hull_met1_penalty: Option<u32>`
  (`Clone, Copy` struct — field slots in cleanly); `Default` →
  `None` (masked posture = today).
- `route_nets_with_progress` (~8217): `let mut hull =
  HullMask::new(db, tech);` then, **before** the streamed
  `build_net_graph` pass, `if cfg.hull_met1_penalty.is_some() {
  hull.unmask_layer(met1_idx) }` where `met1_idx` is resolved once
  from `tech.routing_layers` by name `"met1"` (absent → skip;
  sky130 always has it). This is the single application point —
  graph build (region masking, `hull_masked` census,
  `first_unmasked`/`transit_extend`/`escape_extend`) and every
  route-time legality query see the arm posture.
- `edge_cost` (~2669) gains `mask: &HullMask` and
  `hull_penalty: u32` params. In the plane-edge branch, after the
  segment geometry `(ti, line, c, d)` is known: endpoints are
  `(c, line)-(d, line)` for `Axis::X`, `(line, c)-(line, d)` for
  `Axis::Y`; evaluate `mask.seg_priced(cover, l, …)` only when
  `hull_penalty > 0`, remember the result, and after
  `hit_verdict` (blocked edges still return `None` — the penalty
  never resurrects a block) add it via `saturating_add`. Via and
  relax branches contribute `0`. The `ecost` per-attempt memo is
  unaffected — the surcharge is constant per edge per attempt.
- Plumbing: `route_one_net` gains `hull_penalty: u32` (it already
  holds `mask`); forwards to `extend_once` (new `mask` +
  `hull_penalty` params) and every other production `edge_cost`
  call site (~5088, ~5705, ~5822 — threading `mask`/`hull_penalty`
  into whichever helpers contain them; the penalty never changes
  `Option` blockedness, only magnitude, so attribution semantics
  are unaffected either way — pass it for consistency).
  `route_prepared` resolves `cfg.hull_met1_penalty.unwrap_or(0)`
  once and passes it at the two `route_one_net` call sites
  (~8806, ~8973). The two test call sites (~14868, ~14920) pass
  their mask fixture + `0`.
- `main.rs`: `DrtArgs` gains `--hull-met1-penalty <u32>`
  (`Option<u32>`); the `MazeConfig` literal (~2951) maps it
  through. Flag absent → `None` → masked (today); `0` → open;
  `K` → priced-K.

### L1.3 What deliberately does not change

- `hull_masked_layer` / `hull_host_open_layer` predicates —
  untouched in Phase A (the flag drives the lift, keeping
  flag-off bit-identical).
- Via-edge legality (`NetAdj` via plates, `relaxed_vias`,
  `access_vias`, `attach_offer` Proj stubs): met1 becomes legal
  inside foreign hulls there too once unmasked — **unpenalized**.
  Named approximation: access/via geometry inside hulls is short
  and pin-adjacent; the wirelength metric the gate reads is
  dominated by plane edges. If arm results suggest leakage
  (e.g., share gain concentrated in stub geometry), it is a
  recorded follow-up, not a silent scope expansion.
- `probe_unrouted`, `topos_footprint_bytes`, dump tests: keep the
  masked `HullMask::new` default in Phase A — they are not arm
  legs. The emit log's `hull_masked=` counter (folded from
  `nb.hull_masked`) is the arm-posture verification: every
  unmasked arm must show picorv32 `hull_masked` drop by ~5.24M
  (met1's masked-node count) vs the masked control.
- No `GraphOpts` gating — `HullMask` is the single choke point;
  graph-size growth (~+57% met1 nodes on picorv32) is measured via
  `route_ms`, not gated.

## L2 — arm pipeline (per leg)

For each (design, arm) cell in decision.md §1:

1. **Emit** ×N (N per decision.md):
   `target/release/grus-eda drt --tlef $PDK_TLEF --lef $PDK_LEF
   --def tests/designs/<d>/<d>.placed.def --guide
   tests/designs/<d>/<d>.guide --out-def
   tests/designs/<d>/runs/drt-met1-hull-penalty/<d>.<arm>.run<i>.def
   --no-self-drc [--hull-met1-penalty K]` — release build of the
   patched tree; PDK paths identical to `generate_drt_ours.sh`.
   Detached; picorv32 legs ~12–20 min each.
2. **cmp** the N DEFs pairwise — must be byte-identical
   (decision.md §3 clause 6).
3. **Census**: `python3 tests/designs/met1_underuse_census.py
   --single-def <def> --guide <guide> --tlef $PDK_TLEF --lef
   $PDK_LEF --out runs/…/<d>.<arm>.census.json [--md …]` →
   `unrouted_count` (must equal emit-log `unrouted=`),
   `met1_share`, `met2plus_share`, `wirelength_um_total`.
   Script run ×2 → `cmp` clean (determinism of the instrument).
4. **DRC/antenna**: `target/release/grus-eda drc --tlef $PDK_TLEF
   --lef $PDK_LEF --def <def> --json runs/…/<d>.<arm>.drc.json` →
   `findings_total`, per-rule findings, `antenna.violating_nets`,
   `antenna.violating_pins`.
5. **Row**: emit-log `routed`/`unrouted`/`route_ms`/`hull_masked` +
   census shares + drc counts + `def_sha256_16` → arm table in
   `run-record.md`.

Order of operations (fixed): WP0 bootstrap + masked controls →
verify inertness gate → `open` arms (mechanism-alive check) →
`p8`/`p32`/`p128` → evaluate the decision.md §4 extension rules
(`p512` upward off `p128`, `p4` downward off `p8` — each at most
once, decided before its results) → verdict. gcd/aes legs run
inline (seconds–minutes); picorv32 legs detached in sequence.

**Budget**: picorv32 = masked×1 + open×2 + 3 priced×2 = 7 emits ≈
1.5–2.5 h detached (+2 per extension arm that fires); gcd ~4 s
and aes ~5 min per emit are negligible. If the detached budget
stalls, the pre-registered fallback is: complete all gcd+aes legs
and picorv32 `p8`/`p32` first, `p128` last — never skip a priced
magnitude silently; an unrun leg is recorded `pending` with
reason, and the verdict is computed over completed legs only if
≥3 priced magnitudes landed on picorv32 (otherwise the ticket
reports incomplete, not a verdict).
