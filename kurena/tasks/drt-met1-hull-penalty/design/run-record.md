# drt-met1-hull-penalty — run record

Phase-A arm-sweep record. Created during implementation; every
number below is re-derived by `tests/designs/met1_underuse_census.py`
(`--single-def`), `grus-eda drc --json`, or the emit log — never
hand-entered. Probe DEFs/logs/census/drc JSONs live under
`tests/designs/<d>/runs/drt-met1-hull-penalty/` (gitignored
measurement artifacts).

## 0. Artifact provenance (sha-verified)

| artifact | path | check |
|---|---|---|
| ours picorv32 DEF (cmp target) | `tests/designs/picorv32/picorv32.drt.ours.routed.def` | sha256 `cc96fe38a035446d542d8337a4f5f5306a65714f0a9a4b55e0c8a9c974f89dc8`, 5,380,125 B == `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` (copied from `../drt-antenna-attrib` sibling, WP0) |
| committed routed DEFs | `tests/designs/gcd/gcd.drt.ours.routed.def` + picorv32 ours DEF | sha/cmp vs reference JSONs |
| PDK | `~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/{techlef/…,lef/…}` | same paths as `generate_drt_ours.sh` |
| Phase-A patch | `runs/drt-met1-hull-penalty/phase-a.patch` | `git diff` verbatim, applied to working tree only |

Baseline pins (WP0, re-measured this run):

- `grus-eda drc --json` on committed DEFs → picorv32
  `antenna.violating_nets=119`, findings exactly {met1.2:×3,
  met3.6:×1} = 4; gcd antenna 0, all 50 rules zero findings.
- `met1_underuse_census.py --single-def` → picorv32
  `unrouted_count=1,814` (exact), `wirelength_um_total=159,383.66`
  (== committed `def_metrics.total_wirelength_um`),
  `met1_share=0.109284`, `met2plus_share=0.890621`; gcd
  `unrouted_count=70` (exact), `met1_share=0.146245`,
  `met2plus_share=0.853755`.
- **Anchor note (recorded, not silently passed):** decision.md §2
  quotes the predecessor's arm-table shares (picorv32 met1 0.0970 /
  met2+ 0.8910, implied denominator ≈179.7k µm). The committed
  instrument (`--single-def` → `aggregate_layers`) denominates on
  DEF committed wirelength = 159,383.66 µm — the same total the
  committed reference JSON pins — so this run's shares are
  0.109284 / 0.890621. The predecessor's arm-table WL/share column
  used a different (unreproduced) accounting; every absolute §3
  gate threshold (`unrouted ≤ 1,814`, `met2plus_share ≤ 0.8710`,
  `antenna ≤ 119`, findings composition, gcd `unrouted ≤ 70` /
  findings 0) is unaffected, and all arm-vs-arm deltas below are
  computed on the single consistent instrument. `unrouted`,
  `antenna`, and per-rule findings — the clauses that carried the
  predecessor's verdict — reproduce **exactly**.

## 1. Phase-A patch

Working-tree-only diff (`git diff`, 704 lines, never staged) —
verbatim copy at `runs/drt-met1-hull-penalty/phase-a.patch` (gcd
run dir; identical content, single canonical copy per legs).

Files touched:

- `crates/grus-eda-core/src/drt/graph.rs` (+89): `hull_penalty_layer`
  predicate (met1 only), `HullMask.priced` vec, `unmask_layer`,
  `HullMask::seg_priced` (foreign-hull band-scan, edge-inclusive,
  own-pin cover exempt, early-out unless `!masked && priced`).
- `crates/grus-eda-core/src/drt/maze.rs` (+114/−18):
  `MazeConfig.hull_met1_penalty: Option<u32>` (Default `None`);
  `edge_cost` gains `mask`/`hull_penalty` — `seg_priced` evaluated
  only when `hull_penalty > 0` on plane edges, added via
  `saturating_add` after `hit_verdict` (blocked stays `None`);
  `extend_once`/`extend_clean_miss`/`route_one_net` plumbing;
  `route_nets_with_progress` unmasks met1 pre-build iff
  `is_some()`; `route_prepared` resolves `unwrap_or(0)`; test call
  sites pass fixture mask + `0`.
- `crates/grus-eda-core/src/drt/probe.rs` (+7): `hull_penalty`
  param threaded `probe_unrouted` → `probe_net` → `route_one_net`
  (probe keeps masked `HullMask::new` per legs.md L1.3 — not an
  arm leg).
- `crates/grus-eda/src/main.rs` (+11): `--hull-met1-penalty
  <Option<u32>>` on `DrtArgs` → `MazeConfig` literal.
- `crates/grus-eda-core/tests/drt.rs` (+16/−8): 12
  `probe_unrouted` call sites pass
  `cfg.hull_met1_penalty.unwrap_or(0)`.

Verification on the patched tree:

- `cargo build --release -p grus-eda` — clean (19.3 s).
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- `cargo test --workspace --profile verify` — **green**: 768
  passed / 0 failed / 22 ignored across all binaries (verify
  profile = release + debug-assertions).

## 2. Inertness gate

| leg | design | result |
|---|---|---|
| masked sanity | gcd | **PASS** — `gcd.masked.run1.def` `cmp`-identical to `gcd.drt.ours.routed.def` (emit log `guided=269 routed=199 unrouted=70 route_ms=2036 hull_masked=227182`) |
| masked control | picorv32 | **PASS** — `picorv32.masked.run1.def` `cmp`-identical to committed ours DEF, sha256_16 `cc96fe38a035446d` == reference; emit `unrouted=1,814 hull_masked=8,912,407` == committed log (route_ms=895,562 under sweep contention vs committed 713,898 — output deterministic regardless) |
| masked control | aes | **PASS** — run1/run2 `cmp`-identical; census `unrouted=3,122`, `wl=228,134.3 µm`, `met1_share=0.1056`, `met2plus_share=0.8942` — all §2 anchors exact (baseline findings {met1.2:×2, met3.6:×1}, antenna_nets=205 — recorded, ungated) |

## 3. Arm table

| design | arm | K | routed | unrouted | WL µm | met1 share | met2+ share | antenna | findings | route_ms | hull_masked | DEF sha256_16 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| gcd | masked | — | 199 | 70 | 4,263.0 | 0.1462 | 0.8538 | 0 | 0 | 2,036 | 227,182 | ec48baaf68881b1f |
| gcd | open | 0 | 196 | 73 | 3,816.2 | 0.2457 | 0.7527 | 0 | 0 | 4,241 | 108,431 | 7c4cd38e9aeb9e82 |
| gcd | p8 | 8 | 194 | 75 | 4,074.2 | 0.2231 | 0.7720 | 0 | 0 | 5,631 | 108,431 | 21a3bd5e88d8d154 |
| gcd | p32 | 32 | 194 | 75 | 4,143.6 | 0.2181 | 0.7769 | 0 | 0 | 4,646 | 108,431 | 34a6a0ea60dc841c |
| gcd | p128 | 128 | 195 | 74 | 4,157.1 | 0.2184 | 0.7755 | 0 | 0 | 4,624 | 108,431 | d14ffce980719183 |
| gcd | p512 | 512 | 195 | 74 | 4,157.1 | 0.2184 | 0.7755 | 0 | 0 | 2,894 | 108,431 | d14ffce980719183 |
| gcd | p4 | 4 | _not run — §4 downward rule did not fire (p8: decrease 6.06 pp ≥ 2.0, unrouted 2,094 > 1,814)_ | | | | | | | | | |
| aes | masked | — | 5,917 | 3,122 | 228,134.3 | 0.1056 | 0.8942 | 205 | 3 | 316,869 | 13,587,939 | cb8629c592f2b7a0 |
| aes | open | 0 | 5,913 | 3,126 | 210,684.7 | 0.2494 | 0.7492 | 196 | 3 | 379,702 | 5,378,496 | 407e0c2f56a000bd |
| aes | p8 | 8 | 6,088 | 2,951 | 228,225.1 | 0.2199 | 0.7721 | 188 | 12 {met1.2:1, li.6:11} | 263,894 | 5,378,496 | 5bdc90daee7c0fff |
| aes | p32 | 32 | 6,116 | 2,923 | 231,148.4 | 0.2200 | 0.7706 | 189 | 21 {met1.2:2, li.6:18, met3.6:1} | 301,762 | 5,378,496 | 2745d11aad21461f |
| aes | p128 | 128 | 6,101 | 2,938 | 230,677.1 | 0.2206 | 0.7698 | 189 | 23 {met1.2:2, li.6:20, met3.6:1} | 311,616 | 5,378,496 | 963a7cc0054cb7a5 |
| aes | p512 | 512 | 6,101 | 2,938 | 230,677.1 | 0.2206 | 0.7698 | 189 | 23 {met1.2:2, li.6:20, met3.6:1} | 294,255 | 5,378,496 | 963a7cc0054cb7a5 |
| aes | p4 | 4 | _not run — §4 downward rule did not fire_ | | | | | | | | | |
| picorv32 | masked | — | 4,930 | 1,814 | 159,383.7 | 0.1093 | 0.8906 | 119 | 4 | 895,562 | 8,912,407 | cc96fe38a035446d |
| picorv32 | open | 0 | 4,633 | 2,111 | 223,611.7 | 0.1754 | 0.8237 | 84 | 3 {met1.2:2, met3.6:1} | 963,527 | 3,669,760 | 710a2409f969741c |
| picorv32 | p8 | 8 | 4,650 | 2,094 | 227,440.9 | 0.1648 | 0.8300 | 81 | 12 {met1.2:2, li.6:10} | 744,760 | 3,669,760 | 9554f4d856412cbf |
| picorv32 | p32 | 32 | 4,696 | 2,048 | 231,613.3 | 0.1637 | 0.8303 | 79 | 13 {met1.2:3, li.6:10} | 751,065 | 3,669,760 | da8f55c23d7fe96c |
| picorv32 | p128 | 128 | 4,694 | 2,050 | 231,521.3 | 0.1644 | 0.8294 | 81 | 12 {met1.2:3, li.6:9} | 741,164 | 3,669,760 | b8d3ebec30428087 |
| picorv32 | p512 | 512 | 4,693 | 2,051 | 231,678.3 | 0.1642 | 0.8296 | 80 | 12 {met1.2:3, li.6:9} | 746,121 | 3,669,760 | f91b3a75f3b92d3e |
| picorv32 | p4 | 4 | _not run — §4 downward rule did not fire_ | | | | | | | | | |

`route_ms`/`hull_masked` are emit-log samples: run1 for every row
except **aes masked** (run2 `route_ms=316,869`; run1 was
333,971) and **aes p128** (run2 `route_ms=311,616`; run1 was
293,719). Both runs emitted `cmp`-byte-identical DEFs, so the
figure is a load sample, not a measurement difference — full
per-run values recoverable from `runs/drt-met1-hull-penalty/
<d>.<arm>.run<i>.log`.

## 4. Verdict computation

G = max picorv32 `met2plus_share` decrease across priced arms =
**6.124 pp** (p128: 0.890621 → 0.829376; p8 6.064 / p32 6.036 /
p512 6.107 pp — the response saturates by p128; p512 ≈ p128 on
every design, byte-identical DEFs on gcd+aes, 1-net drift on
picorv32).

Per-arm §3 clause evaluation (priced arms only — masked/open are
controls):

| arm | picorv32 unr ≤1814 | picorv32 met2+ ≤0.8710 | picorv32 ant ≤119 | picorv32 findings ⊆ {met1.2≤3, met3.6≤1} | gcd unr ≤70 & find 0 | cmp×2 |
|---|---|---|---|---|---|---|
| p8 | FAIL 2,094 | pass 0.8300 | pass 81 | **FAIL li.6×10** | FAIL 75 | pass |
| p32 | FAIL 2,048 | pass 0.8303 | pass 79 | **FAIL li.6×10** | FAIL 75 | pass |
| p128 | FAIL 2,050 | pass 0.8294 | pass 81 | **FAIL li.6×9** | FAIL 74 | pass |
| p512 | FAIL 2,051 | pass 0.8296 | pass 80 | **FAIL li.6×9** | FAIL 74 | pass |

Every priced arm moves the share metric ~6 pp in the predicted
direction and stays inside the antenna/findings-total budgets on
picorv32 — but **two independent clauses fail on every arm**: the
unrouted count stays ~200–280 nets over the 1,814 ceiling (the
penalty recovers only ~17–63 of open's +297 net breach even at
K=512, i.e. the response saturates far short of the mask), and the
unmasked arms introduce a new `li.6` finding class (9–10 on
picorv32, 11–20 on aes) that is outside the pinned baseline
composition. The gcd control breaches `unrouted ≤ 70` on every
unmasked arm (73–75), independently foreclosing ship.

```
verdict: penalty-insufficient
G = 6.124 pp ≥ 2.0 pp (not penalty-futile); no priced arm passes
all §3 clauses (expected case per decision.md §4 — "unroutability
still breached", plus a new-rule findings breach).
ship gate clauses per arm: see table above — clauses 1+4 fail on
picorv32, clause 5 fails on gcd, for every priced magnitude.
tie-break: n/a (nothing shipped).
extension rule record: p4 not fired; p512 fired and landed —
saturated (≈p128 everywhere; gcd+aes DEFs byte-identical).
open-arm corroboration: picorv32 open reproduces the predecessor's
  hull-unmask arm essentially exactly — unrouted 2,111 (==), routed
  4,633 (==), WL 223,611.7 vs 223,612 µm, met1 share 0.1754 (==),
  hull_masked 8,912,407 → 3,669,760 (−5,242,647 ≈ the predicted
  ~5.24M met1 masked nodes). gcd open likewise reproduces the
  predecessor's gcd hull-unmask row (73 unrouted / WL 3,816 /
  met1 0.2457 — all ==). Mechanism validated; no site discrepancy.
```

## 5. Runtimes

Emit wall-clock (`time` wrapper where captured; `route_ms` is the
router-internal figure in every emit log — arm table column):

| leg | emit wall-clock | census | drc |
|---|---|---|---|
| gcd all arms (×10 emits) | ~2–5 s each | <1 s each | <1 s each |
| aes masked ×2 | 5 m 34 s / ~6 m | ~40 s each | ~15 s each |
| aes open/p8/p32/p128/p512 ×2 | ~5–7 m each under sweep contention | ~40 s each | ~15 s each |
| picorv32 masked | 14 m 56 s | ~60 s | ~22 s |
| picorv32 open ×2 | 16 m 04 s / ~16 m | ~60 s | ~22 s |
| picorv32 p8/p32/p128/p512 ×2 | 12 m 21 s–12 m 31 s per emit (run1 figures; contention-free tail) | ~60 s each | ~22 s each |

Determinism instrument: every arm's two emits were
`cmp`-verified byte-identical before census (§2/§3); census ran
on run1 for every arm (`<d>.<arm>.census.json`). Instrument
re-runs producing a second census JSON exist for **gcd p512**
(`.run1`/`.run2`), **aes masked** (`.run1`/`.run2`), and
**picorv32 p512** (`.census.json` + `.run2.census.json`) — in
each pair every field except the embedded `def` path is
identical (verified by JSON diff, not raw `cmp`, since the
script records its input path). Arms without a second census
JSON relied on the byte-identical DEFs plus this instrument
check. DRC ran once per arm DEF (`drc --json` is a pure
function of DEF+LEF+TLEF).

## 6. Ran vs pending

- **ran**: all decision.md §1 arms — masked (gcd×1 cmp-gated,
  aes×2, picorv32×1 cmp-gated), open ×2, p8/p32/p128 ×2 on all
  three designs, p512 ×2 on all three (fired per §4), p4 not run
  (rule did not fire). Every priced leg `cmp`-deterministic ×2.
- **pending**: none — the arm matrix is complete; ≥3 priced
  magnitudes landed on picorv32 (4 did: p8/p32/p128/p512).
- **revert evidence** (measurement-only path, probes.md §4):
  `git checkout -- crates/` → release rebuild → gcd masked
  re-emit `gcd.masked.revert.def` `cmp`-identical to committed
  `gcd.drt.ours.routed.def` (baseline restored, patch fully
  excised).

## 7. Phase-A patch diff (verbatim)

`git diff` of the working tree at sweep time — never staged;
identical copy at `runs/drt-met1-hull-penalty/phase-a.patch`
(gitignored). Reverted after this record per WP5.

```diff
diff --git a/crates/grus-eda-core/src/drt/graph.rs b/crates/grus-eda-core/src/drt/graph.rs
index 6a13f1e..0ec51e1 100644
--- a/crates/grus-eda-core/src/drt/graph.rs
+++ b/crates/grus-eda-core/src/drt/graph.rs
@@ -438,6 +438,17 @@ fn hull_host_open_layer(tech: &TechDb, l: usize) -> bool {
     matches!(tech.strings.resolve(tech.routing_layers[l].name), "met1")
 }
 
+/// Layers whose foreign-hull interior stays legal but pays the
+/// `hull_met1_penalty` surcharge (`drt-met1-hull-penalty`): sky130
+/// masters carry no met1 OBS, so met1 transit inside a foreign hull
+/// is legal — the penalty makes it a last-resort escape rather than
+/// a first-class competitor. li1 is never priced (it stays
+/// hard-masked); met2+ are never priced (never masked, no
+/// hull-interior problem).
+fn hull_penalty_layer(tech: &TechDb, l: usize) -> bool {
+    matches!(tech.strings.resolve(tech.routing_layers[l].name), "met1")
+}
+
 /// One y-band of the hull index: instance hulls sharing `[yl, yh]`
 /// (a placement row's cells share both), x-intervals sorted by `xl`
 /// with a prefix-max `xh` so a backward scan stops at the first
@@ -469,6 +480,10 @@ pub struct HullMask {
     /// open to the host net (`hull_host_open_layer`) — OBS marks
     /// carry the legality there, not the cover.
     open: Vec<bool>,
+    /// Per routing layer: foreign-hull-interior segments on this
+    /// layer are legal-but-priced (`hull_penalty_layer`) — queried
+    /// by `seg_priced` only once the mask is lifted off the layer.
+    priced: Vec<bool>,
     /// Sorted by `yl`; `premiy[i] = max(bands[j].yh)` over `j <= i`.
     bands: Vec<HullBand>,
     premiy: Vec<i32>,
@@ -485,6 +500,9 @@ impl HullMask {
         let open: Vec<bool> = (0..tech.routing_layers.len())
             .map(|l| hull_masked_layer(tech, l) && hull_host_open_layer(tech, l))
             .collect();
+        let priced: Vec<bool> = (0..tech.routing_layers.len())
+            .map(|l| hull_penalty_layer(tech, l))
+            .collect();
         let mut bands: Vec<HullBand> = Vec::new();
         for c in 0..db.num_cells() {
             if !matches!(
@@ -532,11 +550,24 @@ impl HullMask {
         HullMask {
             masked,
             open,
+            priced,
             bands,
             premiy,
         }
     }
 
+    /// Lifts the mask on layer `l` — the `--hull-met1-penalty`
+    /// posture: the layer's nodes inside foreign hulls re-enter the
+    /// graph and every legality query while `seg_priced` keeps
+    /// pricing them. `masked[l] = false` short-circuits
+    /// `point_allowed`/`seg_allowed`/`rect_allowed`, so `open[l]`
+    /// is dead for the layer afterwards.
+    pub(crate) fn unmask_layer(&mut self, l: usize) {
+        if let Some(m) = self.masked.get_mut(l) {
+            *m = false;
+        }
+    }
+
     /// Cells whose hull contains `(x, y)` — edge-inclusive, matching
     /// the `pin_nodes` containment convention. Instances abut, never
     /// overlap, so a point meets at most a couple of hulls; `out` is
@@ -728,6 +759,64 @@ impl HullMask {
         }
         true
     }
+
+    /// Priced-segment query — the penalty counterpart of
+    /// `seg_allowed`: `true` iff the axis-aligned segment on layer
+    /// `l` transits the interior of a *foreign* hull (a hull whose
+    /// cell hosts no member pin of the routed net —
+    /// `cover.get(&cell).is_none()`). Early-outs `false` unless the
+    /// layer is unmasked and priced, so masked met1 (flag-off),
+    /// li1, and met2+ all answer `false` at once; host hulls
+    /// (own-pin cover present) are exempt — the own access region
+    /// stays cheap. The hull∩segment test mirrors `seg_allowed`:
+    /// edge-inclusive, a boundary touch counts.
+    pub fn seg_priced(
+        &self,
+        cover: &PinCover,
+        l: u8,
+        x1: i32,
+        y1: i32,
+        x2: i32,
+        y2: i32,
+    ) -> bool {
+        let li = l as usize;
+        if self.masked.get(li).copied().unwrap_or(false)
+            || !self.priced.get(li).copied().unwrap_or(false)
+        {
+            return false;
+        }
+        let (xlo, xhi) = (x1.min(x2), x1.max(x2));
+        let (ylo, yhi) = (y1.min(y2), y1.max(y2));
+        let pos = self.bands.partition_point(|b| b.yl <= yhi);
+        for i in (0..pos).rev() {
+            if self.premiy[i] < ylo {
+                break;
+            }
+            let b = &self.bands[i];
+            if b.yh < ylo || b.yl > yhi {
+                continue;
+            }
+            let xp = b.ivs.partition_point(|iv| iv.0 <= xhi);
+            for j in (0..xp).rev() {
+                if b.premix[j] < xlo {
+                    break;
+                }
+                let (xl, xh, c) = b.ivs[j];
+                if xl > xhi {
+                    continue;
+                }
+                let (sxl, sxh) = (xlo.max(xl), xhi.min(xh));
+                let (syl, syh) = (ylo.max(b.yl), yhi.min(b.yh));
+                if sxl > sxh || syl > syh {
+                    continue;
+                }
+                if cover.get(&c).is_none() {
+                    return true;
+                }
+            }
+        }
+        false
+    }
 }
 
 /// `build_route_graphs_ext`'s transit-layer extension: adds every
diff --git a/crates/grus-eda-core/src/drt/maze.rs b/crates/grus-eda-core/src/drt/maze.rs
index 04c2dd8..3d543b8 100644
--- a/crates/grus-eda-core/src/drt/maze.rs
+++ b/crates/grus-eda-core/src/drt/maze.rs
@@ -166,6 +166,13 @@ pub struct MazeConfig {
     /// `BothParties`: the displacer rule is opt-in until the card's
     /// ship-posture decision lands.
     pub ripup: RipupMode,
+    /// Hull-interior met1 surcharge (`drt-met1-hull-penalty`):
+    /// `None` — the masked posture (met1 inside foreign hulls stays
+    /// masked, today's default); `Some(0)` — met1 unmasked and
+    /// unpenalized; `Some(K)` — met1 unmasked with a flat `K` added
+    /// to `edge_cost` on every plane edge whose segment transits a
+    /// foreign cell hull (`HullMask::seg_priced`).
+    pub hull_met1_penalty: Option<u32>,
 }
 
 impl Default for MazeConfig {
@@ -179,6 +186,7 @@ impl Default for MazeConfig {
             attach_block_price: ATTACH_BLOCK_PRICE,
             steer_surcharge: SteerSurcharge::default(),
             ripup: RipupMode::BothParties,
+            hull_met1_penalty: None,
         }
     }
 }
@@ -2674,6 +2682,8 @@ fn edge_cost(
     occ: &Occupancy,
     relax: &[RelaxedVia],
     cover: &PinCover,
+    mask: &HullMask,
+    hull_penalty: u32,
     eidx: u32,
     own: u32,
     hist: u32,
@@ -2693,6 +2703,10 @@ fn edge_cost(
     let e_plane = g.edges.len() as u32;
     let v_plane = e_plane + g.via_edges.len() as u32;
     let base;
+    // `hull_met1_penalty`: flat surcharge on plane edges transiting a
+    // foreign hull — plane edges only; via/relax geometry inside
+    // hulls stays unpenalized (the named approximation).
+    let mut hull_priced = false;
     if eidx < e_plane {
         let e = &g.edges[eidx as usize];
         let (na, nb) = (&g.nodes[e.a as usize], &g.nodes[e.b as usize]);
@@ -2717,6 +2731,11 @@ fn edge_cost(
         } else {
             OFF_AXIS_COST
         };
+        hull_priced = hull_penalty > 0
+            && match e.axis {
+                Axis::X => mask.seg_priced(cover, l, c, line, d, line),
+                Axis::Y => mask.seg_priced(cover, l, line, c, line, d),
+            };
         let from = hits.len();
         occ.scan_wire(e.axis, l, ti, c, d, hits);
         let w2 = occ.halfw[l as usize];
@@ -2779,6 +2798,9 @@ fn edge_cost(
         }
     }
     let mut extra = hit_verdict(hits, own, hist, hard, mode)?;
+    if hull_priced {
+        extra = extra.saturating_add(hull_penalty);
+    }
     if res_active {
         res_hist.stats.bump(|s| &s.edges_priced, 1);
         // Distinct keys across the edge's committed rects — a
@@ -4732,6 +4754,8 @@ impl<'t> NetRun<'t> {
         hard: bool,
         mode: OccMode,
         res_hist: &ResHist,
+        mask: &HullMask,
+        hull_penalty: u32,
         attach_offers: Option<&[Vec<AttachOffer>]>,
         stats: &mut AttachStats,
         attach_block_price: u32,
@@ -4874,6 +4898,8 @@ impl<'t> NetRun<'t> {
                         occ,
                         &adj.relax,
                         &topo.cover,
+                        mask,
+                        hull_penalty,
                         eidx,
                         own,
                         hist,
@@ -5020,6 +5046,8 @@ impl<'t> NetRun<'t> {
         hard: bool,
         mode: OccMode,
         res_hist: &ResHist,
+        mask: &HullMask,
+        hull_penalty: u32,
         offers: &[Vec<AttachOffer>],
         budget: &mut u64,
     ) {
@@ -5093,6 +5121,8 @@ impl<'t> NetRun<'t> {
                             occ,
                             &adj.relax,
                             &topo.cover,
+                            mask,
+                            hull_penalty,
                             eidx,
                             own,
                             hist,
@@ -5180,6 +5210,10 @@ pub(crate) fn route_one_net(
     vias: &ViaTable,
     occ: &Occupancy,
     mask: &HullMask,
+    // Resolved `MazeConfig::hull_met1_penalty` (`unwrap_or(0)`) — the
+    // flat `edge_cost` surcharge on foreign-hull-interior plane
+    // edges; `0` leaves `seg_priced` unevaluated.
+    hull_penalty: u32,
     hist: u32,
     hard: bool,
     mode: OccMode,
@@ -5396,6 +5430,8 @@ pub(crate) fn route_one_net(
                 hard,
                 mode,
                 res_hist,
+                mask,
+                hull_penalty,
                 attach_offers.as_ref().map(|(offers, _)| offers.as_slice()),
                 stats,
                 attach_block_price,
@@ -5710,6 +5746,8 @@ pub(crate) fn route_one_net(
                             occ,
                             &adj.relax,
                             &topo.cover,
+                            mask,
+                            hull_penalty,
                             eidx,
                             g.net.0,
                             hist,
@@ -5827,6 +5865,8 @@ pub(crate) fn route_one_net(
                                 occ,
                                 &adj.relax,
                                 &topo.cover,
+                                mask,
+                                hull_penalty,
                                 eidx,
                                 g.net.0,
                                 hist,
@@ -5957,8 +5997,8 @@ pub(crate) fn route_one_net(
         let t = std::time::Instant::now();
         let mut budget = g.nodes.len() as u64;
         run.extend_clean_miss(
-            g, tracks, tech, vias, occ, g.net.0, hist, hard, mode, res_hist, offers,
-            &mut budget,
+            g, tracks, tech, vias, occ, g.net.0, hist, hard, mode, res_hist, mask,
+            hull_penalty, offers, &mut budget,
         );
         phases.extend += t.elapsed();
     }
@@ -8214,7 +8254,19 @@ pub fn route_nets_with_progress(
     let mem_on = crate::drt::mem::enabled();
     let t0 = std::time::Instant::now();
     let n = join.nets.len();
-    let hull = HullMask::new(db, tech);
+    let mut hull = HullMask::new(db, tech);
+    // `hull_met1_penalty` posture: any `Some(_)` — `0` (open) or `K`
+    // (priced) — lifts met1's mask before the streamed graph build so
+    // region masking, `hull_masked` census, and every route-time
+    // legality query see the arm posture; `None` keeps today's mask.
+    if cfg.hull_met1_penalty.is_some()
+        && let Some(l) = tech
+            .routing_layers
+            .iter()
+            .position(|r| tech.strings.resolve(r.name) == "met1")
+    {
+        hull.unmask_layer(l);
+    }
     let mut occ = Occupancy::new(tech, tracks);
     premark_obs(db, tech, &mut occ);
     if timing {
@@ -8589,6 +8641,9 @@ fn route_prepared(
     // step, not `res_hist.enabled()` (same truth today, but the
     // resolution stays a pure config function).
     let displacer = cfg.displacer();
+    // Resolved `hull_met1_penalty` — `None`/`Some(0)` both price `0`
+    // (`seg_priced` stays unevaluated); only `Some(K>0)` surcharges.
+    let hull_penalty = cfg.hull_met1_penalty.unwrap_or(0);
     let mut bad: Vec<usize> = (0..n).collect();
     // `perf-drt-jpeg-2` S5b: size-gated `(NetGraph, NetAdj)` reuse
     // across attempts and iterations — a pure-function cache, so a
@@ -8804,9 +8859,10 @@ fn route_prepared(
                 // ignore `cfg.threads`.
                 let outcome = pool.install(|| {
                     route_one_net(
-                        db, tech, tracks, g, &topos[i], adj, vias, &occ, hull, hist[i], true,
-                        cfg.occ, &res_hist, &mut attach_iter, &mut ac, cfg.wave_steer,
-                        cfg.attach_block_price, cfg.steer_surcharge, displacer, &mut ph,
+                        db, tech, tracks, g, &topos[i], adj, vias, &occ, hull, hull_penalty,
+                        hist[i], true, cfg.occ, &res_hist, &mut attach_iter, &mut ac,
+                        cfg.wave_steer, cfg.attach_block_price, cfg.steer_surcharge, displacer,
+                        &mut ph,
                     )
                 });
                 ph.route = tr.elapsed();
@@ -8971,9 +9027,10 @@ fn route_prepared(
                         let mut ac = AttachAttemptCensus::new();
                         let tr = std::time::Instant::now();
                         let out = route_one_net(
-                            db, tech, tracks, g, &topos[i], adj, vias, &occ, hull, hist[i],
-                            hard, cfg.occ, &res_hist, &mut st, &mut ac, cfg.wave_steer,
-                            cfg.attach_block_price, cfg.steer_surcharge, displacer, &mut ph,
+                            db, tech, tracks, g, &topos[i], adj, vias, &occ, hull,
+                            hull_penalty, hist[i], hard, cfg.occ, &res_hist, &mut st, &mut ac,
+                            cfg.wave_steer, cfg.attach_block_price, cfg.steer_surcharge,
+                            displacer, &mut ph,
                         );
                         ph.route = tr.elapsed();
                         if timing {
@@ -10478,7 +10535,7 @@ mod tests {
         let topo = NetTopo::new(&db, &tech, &tracks, &g, &vias, &occ, &mask);
         let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
         let outcome = route_one_net(
-            &db, &tech, &tracks, &g, &topo, &adj, &vias, &occ, &mask, 0, false, cfg.occ,
+            &db, &tech, &tracks, &g, &topo, &adj, &vias, &occ, &mask, 0, 0, false, cfg.occ,
             &ResHist::default(),
             &mut AttachStats::default(),
             &mut AttachAttemptCensus::new(),
@@ -11946,6 +12003,7 @@ mod tests {
             &fx.occ,
             &fx.mask,
             0,
+            0,
             false,
             OccMode::Enabled,
             &ResHist::default(),
@@ -12216,6 +12274,7 @@ mod tests {
             &occ,
             &mask,
             0,
+            0,
             false,
             OccMode::Enabled,
             &ResHist::default(),
@@ -12261,6 +12320,7 @@ mod tests {
             &fx.occ,
             &fx.mask,
             0,
+            0,
             false,
             OccMode::Enabled,
             &ResHist::default(),
@@ -12330,6 +12390,7 @@ mod tests {
             &fx.occ,
             &fx.mask,
             0,
+            0,
             false,
             OccMode::Enabled,
             &ResHist::default(),
@@ -12376,6 +12437,7 @@ mod tests {
             &fx.occ,
             &fx.mask,
             0,
+            0,
             false,
             OccMode::Enabled,
             &ResHist::default(),
@@ -13088,6 +13150,7 @@ mod tests {
             &occ,
             &mask,
             0,
+            0,
             false,
             OccMode::Enabled,
             &ResHist::default(),
@@ -13160,6 +13223,7 @@ mod tests {
                 &occ,
                 &mask,
                 0,
+                0,
                 hard,
                 mode,
                 &ResHist::default(),
@@ -13562,6 +13626,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 None,
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
@@ -13587,6 +13653,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 Some(&offers),
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
@@ -13630,6 +13698,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 Some(&offers),
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
@@ -13667,6 +13737,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 None,
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
@@ -13691,6 +13763,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 Some(&offers),
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
@@ -13727,6 +13801,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 Some(&offers),
                 stats,
                 block_price,
@@ -13746,6 +13822,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &ResHist::default(),
+                &fx.mask,
+                0,
                 Some(&offers),
                 stats,
                 block_price,
@@ -13881,6 +13959,8 @@ mod tests {
                         false,
                         OccMode::Enabled,
                         &ResHist::default(),
+                        &fx.mask,
+                        0,
                         offers_arg,
                         &mut stats,
                         ATTACH_BLOCK_PRICE,
@@ -14862,12 +14942,13 @@ mod tests {
     #[test]
     fn test_edge_cost_res_hist() {
         let (tech, tracks, g, vias, cover, occ, demand) = res_hist_fixture();
+        let mask = HullMask::new(&toy_db(), &tech);
         let cost = |occ: &Occupancy, res_hist: &ResHist, hard: bool, mode: OccMode| {
             let mut hits = Vec::new();
             let mut keys = Vec::new();
             edge_cost(
-                &g, &tracks, &tech, &vias, occ, &[], &cover, 0, 0, 0, hard, mode, &mut hits,
-                res_hist, &mut keys,
+                &g, &tracks, &tech, &vias, occ, &[], &cover, &mask, 0, 0, 0, 0, hard, mode,
+                &mut hits, res_hist, &mut keys,
             )
         };
         // Seed: every cell the edge's committed rect covers, demand 1
@@ -14914,12 +14995,13 @@ mod tests {
     #[test]
     fn test_res_hist_step_zero_inert() {
         let (tech, tracks, g, vias, cover, occ, demand) = res_hist_fixture();
+        let mask = HullMask::new(&toy_db(), &tech);
         let cost = |res_hist: &ResHist| {
             let mut hits = Vec::new();
             let mut keys = Vec::new();
             edge_cost(
-                &g, &tracks, &tech, &vias, &occ, &[], &cover, 0, 0, 0, false, OccMode::Enabled,
-                &mut hits, res_hist, &mut keys,
+                &g, &tracks, &tech, &vias, &occ, &[], &cover, &mask, 0, 0, 0, 0, false,
+                OccMode::Enabled, &mut hits, res_hist, &mut keys,
             )
         };
         let mut zero = ResHist::new(&tech, &tracks, 0);
@@ -15644,6 +15726,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &res_hist,
+                &fx.mask,
+                0,
                 None,
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
@@ -15688,6 +15772,8 @@ mod tests {
                 false,
                 OccMode::Enabled,
                 &res_hist,
+                &fx.mask,
+                0,
                 None,
                 &mut stats,
                 ATTACH_BLOCK_PRICE,
diff --git a/crates/grus-eda-core/src/drt/probe.rs b/crates/grus-eda-core/src/drt/probe.rs
index c7edcdb..2504392 100644
--- a/crates/grus-eda-core/src/drt/probe.rs
+++ b/crates/grus-eda-core/src/drt/probe.rs
@@ -345,6 +345,10 @@ pub fn probe_unrouted(
     wave_steer: bool,
     attach_block_price: u32,
     steer_surcharge: SteerSurcharge,
+    // Resolved `MazeConfig::hull_met1_penalty` of the route leg —
+    // the probe re-runs the same algorithm, so `edge_cost` must see
+    // the same foreign-hull surcharge.
+    hull_penalty: u32,
     // Resolved `MazeConfig::displacer` of the route leg — the probe
     // re-runs the same algorithm, so the B1 clean-miss extension
     // (`drt-neg-attach-residual`) must see the same gate.
@@ -397,6 +401,7 @@ pub fn probe_unrouted(
                     wave_steer,
                     attach_block_price,
                     steer_surcharge,
+                    hull_penalty,
                     displacer,
                 )
             })
@@ -430,6 +435,7 @@ fn probe_net(
     wave_steer: bool,
     attach_block_price: u32,
     steer_surcharge: SteerSurcharge,
+    hull_penalty: u32,
     displacer: bool,
 ) -> ProbeNet {
     let i = *net_idx.get(&u.net.0).expect("unrouted net must be guided");
@@ -454,6 +460,7 @@ fn probe_net(
         vias,
         occ,
         hull,
+        hull_penalty,
         0,
         false,
         OccMode::Enabled,
diff --git a/crates/grus-eda-core/tests/drt.rs b/crates/grus-eda-core/tests/drt.rs
index 225fca3..3696a49 100644
--- a/crates/grus-eda-core/tests/drt.rs
+++ b/crates/grus-eda-core/tests/drt.rs
@@ -4823,7 +4823,7 @@ fn test_unrouted_probe_gcd() {
         &leg.vias,
         &leg.route,
     );
-    let rep = probe_unrouted(db, tech, tracks, join, LOADED_OPTS, vias, r, 0, leg.cfg.wave_steer, leg.cfg.attach_block_price, leg.cfg.steer_surcharge, leg.cfg.displacer());
+    let rep = probe_unrouted(db, tech, tracks, join, LOADED_OPTS, vias, r, 0, leg.cfg.wave_steer, leg.cfg.attach_block_price, leg.cfg.steer_surcharge, leg.cfg.hull_met1_penalty.unwrap_or(0), leg.cfg.displacer());
     probe_report_lines("gcd", &rep, db);
     assert_probe_coverage(&rep, db, r);
     // `drt-neg-wave-residual`: the blocker extension is
@@ -4910,6 +4910,7 @@ fn test_unrouted_probe_gcd_steer() {
         leg.cfg.wave_steer,
         leg.cfg.attach_block_price,
         leg.cfg.steer_surcharge,
+        leg.cfg.hull_met1_penalty.unwrap_or(0),
         leg.cfg.displacer(),
     );
     probe_report_lines("gcd-steer", &rep, &leg.db);
@@ -4935,6 +4936,7 @@ fn test_unrouted_probe_deterministic_gcd() {
             leg.cfg.wave_steer,
             leg.cfg.attach_block_price,
             leg.cfg.steer_surcharge,
+            leg.cfg.hull_met1_penalty.unwrap_or(0),
             leg.cfg.displacer(),
         )
     };
@@ -4968,7 +4970,7 @@ fn test_unrouted_probe_pin_collision() {
     );
     let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
     assert_eq!(r.unrouted.len(), 1, "{:?}", r.unrouted);
-    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.displacer());
+    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.hull_met1_penalty.unwrap_or(0), cfg.displacer());
     probe_report_lines("pin_collision", &rep, &db);
     assert_probe_coverage(&rep, &db, &r);
     let p = probe_find(&rep, &db, "n1", "u0/A");
@@ -5015,7 +5017,7 @@ fn test_unrouted_probe_geom_disjoint() {
     );
     let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
     assert_eq!(r.unrouted.len(), 2, "{:?}", r.unrouted);
-    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.displacer());
+    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.hull_met1_penalty.unwrap_or(0), cfg.displacer());
     probe_report_lines("geom_disjoint", &rep, &db);
     assert_probe_coverage(&rep, &db, &r);
     let p = probe_find(&rep, &db, "n1", "u0/A");
@@ -5063,7 +5065,7 @@ fn test_unrouted_probe_geom_obs_sealed() {
     let join = maze_guide(&db, &tech, guide);
     let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
     assert_eq!(r.unrouted.len(), 1, "{:?}", r.unrouted);
-    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.displacer());
+    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.hull_met1_penalty.unwrap_or(0), cfg.displacer());
     probe_report_lines("geom_obs_sealed", &rep, &db);
     assert_probe_coverage(&rep, &db, &r);
     let p = probe_find(&rep, &db, "n3", "u2/C");
@@ -5111,6 +5113,7 @@ fn test_unrouted_probe_picorv32() {
         leg.cfg.wave_steer,
         leg.cfg.attach_block_price,
         leg.cfg.steer_surcharge,
+        leg.cfg.hull_met1_penalty.unwrap_or(0),
         leg.cfg.displacer(),
     );
     probe_report_lines("picorv32", &rep, &leg.db);
@@ -5230,6 +5233,7 @@ fn test_unrouted_probe_picorv32_steer() {
         leg.cfg.wave_steer,
         leg.cfg.attach_block_price,
         leg.cfg.steer_surcharge,
+        leg.cfg.hull_met1_penalty.unwrap_or(0),
         leg.cfg.displacer(),
     );
     probe_report_lines("picorv32-steer", &rep, &leg.db);
@@ -5267,6 +5271,7 @@ fn test_unrouted_probe_gcd_s4() {
         leg.cfg.wave_steer,
         leg.cfg.attach_block_price,
         leg.cfg.steer_surcharge,
+        leg.cfg.hull_met1_penalty.unwrap_or(0),
         leg.cfg.displacer(),
     );
     probe_report_lines("gcd-s4", &rep, &leg.db);
@@ -5541,6 +5546,7 @@ fn test_unrouted_probe_picorv32_s4() {
         leg.cfg.wave_steer,
         leg.cfg.attach_block_price,
         leg.cfg.steer_surcharge,
+        leg.cfg.hull_met1_penalty.unwrap_or(0),
         leg.cfg.displacer(),
     );
     probe_report_lines("picorv32-s4", &rep, &leg.db);
@@ -6065,6 +6071,7 @@ fn quality_scoping_census(name: &str, leg: &'static RoutedLeg, digest_pin: Optio
         leg.cfg.wave_steer,
         leg.cfg.attach_block_price,
         leg.cfg.steer_surcharge,
+        leg.cfg.hull_met1_penalty.unwrap_or(0),
         leg.cfg.displacer(),
     );
     println!("{name}: probe_ms={}", rep.elapsed.as_millis());
@@ -6518,6 +6525,7 @@ fn jpeg_probe_chunks(name: &str, leg: &RoutedLeg) -> ProbeReport {
             leg.cfg.wave_steer,
             leg.cfg.attach_block_price,
             leg.cfg.steer_surcharge,
+            leg.cfg.hull_met1_penalty.unwrap_or(0),
             leg.cfg.displacer(),
         );
         // One summary line per chunk — all 13 `RootCause` classes,
diff --git a/crates/grus-eda/src/main.rs b/crates/grus-eda/src/main.rs
index ff1ca62..03e8231 100644
--- a/crates/grus-eda/src/main.rs
+++ b/crates/grus-eda/src/main.rs
@@ -1122,6 +1122,16 @@ struct DrtArgs {
                 --res-hist-step/--ripup-mode is a parse error."
     )]
     preset: Option<PresetArg>,
+
+    #[arg(
+        long,
+        help = "Hull-interior met1 posture (drt-met1-hull-penalty): absent \
+                keeps met1 masked inside foreign cell hulls (default); \
+                0 unmasks met1 with no surcharge; K>0 unmasks met1 and \
+                adds a flat K to edge_cost on plane edges transiting a \
+                foreign hull — legal-but-costly last-resort escape"
+    )]
+    hull_met1_penalty: Option<u32>,
 }
 
 /// Shared load path of the `congestion` and `route` arms: tech + placed DEF
@@ -2957,6 +2967,7 @@ fn run(cli: Cli) -> anyhow::Result<()> {
                     attach_block_price: args.attach_block_price,
                     steer_surcharge: args.steer_surcharge.into(),
                     ripup,
+                    hull_met1_penalty: args.hull_met1_penalty,
                 },
                 Some(&mut sink),
             );
```
