# drt-met1-underuse — overview

Attribute **why** the router avoids met1 before fixing anything.
`drt-router-quality-scoping` (merged, verdict
`mechanism-named:layer-allocation`) isolated the routing-quality
gap: on the common 4,930-net routed set ours puts **89.1%** of
wirelength on met2+ vs OpenROAD's **57.0%** (+32pp). The layer
census shows the asymmetry is met1: ours routes only
**17.4k µm on met1** vs OpenROAD's **133.5k µm** — we push length
onto met2/met3 (and met5) that OpenROAD keeps on met1. This drives
both named residuals: the antenna tail (ours' violators carry
met2+ share 0.974) and part of the geometric floor (upper-layer
congestion walls).

Phase B of that ticket already showed a blunt `edge_cost`
layer-bias moves the metric but costs +12/+11 unrouted nets — the
gate breach means "prefer met1" is not free; something structural
makes met1 expensive or unreachable in our router. This ticket
names the bottleneck class first (`access-stack` /
`track-supply` / `cost-term` / `structural` / `diffuse`), then
ships one bounded fix only if the mechanism is named and a fix
stays inside the unrouted gate.

**Constraint interpretation (flagged for review):** the spec's
hard constraint "No `crates/` src change unless Phase B ships"
reads on the *landing diff*. Phase-A counterfactual probes need
either guide surgery (no src change — primary instrument) or a
temporary `maze.rs` cost patch for the met1-cost-zeroed/bias arms
the spec names (working-tree-only, reverted before any commit,
diff recorded verbatim in run-record — the same pattern the
scoping ticket's Phase-B arms used). Test-side `#[ignore]`d dumps
in `crates/grus-eda-core/tests/drt.rs` are the `drt-jpeg-
residual-census`/`drt-router-quality-scoping` precedent: no `src/`
change, no routing behavior, no goldens, no version. If the strict
reading forbids even reverted probe patches, the cost-term arm
degrades to guide-surgery + audit evidence and `cost-term` cannot
PASS — recorded here so the gate decides knowingly.

## Design doc map

- `decision.md` — **the pre-registered verdict gate** (written
  before any probe result is examined): bottleneck class
  definitions + primary metrics + thresholds + dominance rule +
  Phase-B eligibility. Authoritative.
- `legs.md` — the four Phase-A legs: met1 supply/demand table,
  access-stack census, cost-term audit, counterfactual probes —
  concrete instruments, scripts, test-side dumps, and the
  interpretation matrix mapping metric outcomes to verdicts.
- `measurement.md` — captures, joins, cmp-clean protocol,
  runtimes, docs surfaces.
- `probes.md` — artifact bootstrap: which committed/sibling
  artifacts are the measured DEFs, sha verification, guide-surgery
  variant construction, cost-patch probe procedure.
- `phase-b.md` — conditional fix: candidate boundedness
  assessment per class + invariants.
- `steps.md` — ordered work packages + commit plan.
- `docs.md` — `docs/` update spec.
- `run-record.md` — created during implementation with the
  measured tables, probe arms, and verdict.

## Measured state (verified on this worktree, 2026-12-09)

| surface | value | source |
|---|---|---|
| workspace version | `0.18.20` | `Cargo.toml` |
| ours DEF (`picorv32.drt.ours.routed.def`) | **absent here** (gitignored); sibling worktree `.kurena/wt/e7-antenna-refresh` holds the measured artifact, sha256 `cc96fe38a035446d…`, 5,380,125 B — == committed `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` | verified this session |
| ours emit log | `…/e7-antenna-refresh/tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log` (188,529 B) | verified this session |
| OpenROAD DEF (`picorv32.routed.def`) | on disk, sha256_16 `9f5bf14bee45454a`, 7,021,765 B — == `picorv32.drc.reference.json` `input_def_sha_prefix`/`size` | verified this session |
| guide | `picorv32.guide` committed; **all 6,744 guided nets carry li1+met1 boxes**; per-net layer sets: {li1,met1}=2,220 / {+met2}=4,211 / {+met3}=234 / {+met4}=76 / {+met5}=3; box counts li1 21,876 / met1 28,452 / met2 12,015 / met3 971 / met4 110 / met5 3 | computed this session |
| track grids (`picorv32.placed.def` TRACKS) | li1 X460/Y340, met1 340/340, met2 460/460, met3 680/680, met4 920/920, met5 3400/3400 DBU; die 481,715×492,435 DBU | verified this session |
| layer wirelength (committed/scoping census) | ours li1=15.2 met1=17,418.1 met2=92,443.3 met3=43,955.9 met4=3,107.4 met5=2,443.8; oroute met1=133,461.7 met2=158,775.0 met3=25,388.4 met4=2,537.1 | `route_quality_census` run-record |
| met1 segment shape (**planning peek — non-authoritative**) | ours: 99.9% inside guide met1 boxes, median seg 517 DBU, p90 2,500, 46.3% of met1 µm in <2µm segments; oroute: 89.8% inside guide met1 boxes, median 1,380, p90 9,660, max 175,260, 10.8% <2µm — ours' met1 looks stub-dominated, oroute's is through-route | peek this session, tool re-derives |
| via counts | ours {mcon 9,569, via 15,300, via2 4,591, via3 142, via4 72} = 29,674; oroute {26,365, 31,789, 1,784, 90} = 60,028 — M1M2 `via` ours 15,300 vs oroute 31,789 | committed `def_metrics`/`variants.baseline` |
| strict via-edge census (picorv32, `docs/e6-drt.md` §6) | li1–met1 180,427 / met1–met2 11,148 / met2–met3 **0** (grid gap, named residual) / met3–met4 47 / met4–met5 0; relaxed vias add ≤`RELAX_K`=3 confined edges per node per pair | committed test pins |
| region model (`graph.rs::net_region`) | per (net, layer): guide box layers ∪ {top_guided+`spare_above`}; CLI hardcodes `spare_above: 1` (`main.rs` ~2904); met1 nodes exist only inside guide met1 box XYs — **met1 is offered for through-routing on every net, not access-only by construction** | code read this session |
| hull mask (`graph.rs`) | li1+met1 masked inside foreign cell hulls; met1 is `hull_host_open_layer` — interior open inside hulls hosting the net's own pins; met2+ unmasked | code read this session |
| `edge_cost` (`maze.rs` ~2669) | wire `base = PREF_COST(1)\|OFF_AXIS_COST(2)` per track step — **pitch-blind**; via `base = VIA_COST(4)` flat; `+ (OCC_PENALTY(8)+hist·HIST_STEP(8))·foreign` + `res_hist` term — **no per-layer term exists** | code read this session |
| per-µm price under flat per-step | ∝ 1/pitch: met1 1/340 ≈ 2.94, met2 1/460 ≈ 2.17, met3 1/680 ≈ 1.47, met4 1/920 ≈ 1.09, met5 1/3400 ≈ 0.29 (pref-axis cost per DBU, relative) — **met1 is the most expensive layer per µm** | derived from TRACKS + constants |
| unrouted gate | picorv32 default posture `unrouted ≤ 1,814`, `lef_expressible` ≤ pinned residuals | acceptance |
| probe designs | gcd: committed ours+oroute DEF pair + guide (full comparison, fast); aes: `aes.guide`+`aes.placed.def` committed, **no routed DEFs** (ours-side counterfactuals only); picorv32: posture of record, emit ~12 min detached | verified this session |
| emit cost | `generate_drt_ours.sh picorv32` ≈ 12 min at v0.18.20 (`route_ms=713898`); gcd route seconds–minutes; `--max-iters`/`--no-self-drc` shorten | prior run-records |

Three structural facts constrain the hypothesis space (recorded
so the pre-registration is honest about what it prices):

1. **met1 is offered, not withheld.** Every guided net's region
   includes met1 wherever its guide has met1 boxes — and every net
   has them. The binding constraints are *where*: box XYs only,
   hull-masked inside foreign cells (channel + own-host only), and
   via edges only at shared/relaxed crossings. Whether that offer
   is *sufficient* is leg L1/L4's question, not an assumption.
2. **Flat per-step pricing systematically taxes fine pitch.** A
   met1 track step covers 340 DBU for the same `PREF_COST`/`OFF_AXIS_COST`
   a met5 step covers 3,400 — met1 is ~10× met5's per-µm price.
   This is the strongest *a priori* cost-term suspect, but the
   scoping arms proved perturbing it costs unrouted nets — the
   knife-edge is the constraint Phase B must respect.
3. **ours' met1 is stub-shaped (peek).** 46% of our met1 µm sits
   in <2µm segments vs oroute's 11% — consistent with met1
   surviving only as the access-stack layer while trunks climb.
   Whether that is cost, supply, or construction is exactly what
   Phase A must name.

## Verdict gate (pre-registered — decision.md §1)

Five classes, one primary metric each, fixed thresholds,
dominance rule, hypothesis verdict lines. Phase B ships only on
`mechanism-named:<class>` + a bounded site + all invariants.

## Risks / stop conditions

- Sibling artifacts missing/sha-mismatched AND re-emit cannot
  complete → ours-side legs pending with repro commands; never
  fabricate numbers.
- Re-emitted DEF sha ≠ `cc96fe38a035446d…` → route-drift stop.
- Census integrity anchors fail (wirelength/via totals vs
  committed references, violating sets, unrouted list) →
  parser/drift finding: stop before committing tables.
- Test-leg route divergence (digest/literal asserts) →
  determinism finding: stop.
- Cost-patch probe arms are working-tree-only: any accidental
  stage/commit of the patch is a process violation — run-record
  carries the patch diff + revert evidence.
- Phase B invariant breach (unrouted >1,814, lef_expressible
  > pinned, antenna join not exact, gcd red) → revert to
  measurement-only, record the failed arm.
- Guide-surgery variants change the *input*, not the router —
  probe DEFs are measurement artifacts under `runs/`, never
  goldens.

## Files

- `tests/designs/met1_underuse_census.py` (new — legs L1/L2-DEF/
  L4-DEF tables + integrity gates; imports `antenna_decompose` +
  `route_quality_census` helpers)
- `crates/grus-eda-core/tests/drt.rs` (`#[ignore]`d dump tests —
  `MA|`/`GN|`/`GV|` lines; test-side only, no `src/` change)
- `tests/designs/picorv32/picorv32.drt.ours.routed.def`
  (gitignored — copied after sha check, or regenerated)
- `tests/designs/{picorv32,gcd,aes}/runs/drt-met1-underuse/`
  (gitignored probe/variant artifacts)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `kurena/tasks/drt-met1-underuse/design/`
- Phase B only: `crates/grus-eda-core/src/drt/{maze,graph,
  tracks,access}.rs` (fix site TBD by verdict), `Cargo.toml`
  (version bump, same commit), `crates/grus-eda-core/tests/drt.rs`
  (pins only if they move),
  `tests/designs/picorv32/picorv32.drt.ours.reference.json`
  (regenerated by `check_drt_ours.sh` if a fix ships)
