# measurement — plan (nothing measured yet)

This file is the *plan* for the Step-4 legs — it becomes the record
when `docs/results.md` gets its entry. Baseline values below are the
committed pins; every steered number is TBD until the legs run.

Machine context (prior legs, same host class): Mac mini M4, 10
cores, 16 GB; release `cargo build --release -p grus-eda`.
Sweep/measurement invocation precedent (`docs/results.md`
2026-11-30 entries):

```
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef <nom.tlef> --lef <sky130_fd_sc_hd.lef> \
  --def <d>.placed.def --guide <d>.guide \
  --out-def <out> --reference <d>.drt.reference.json \
  --no-self-drc [--wave-steer]
```

gcd: `tests/designs/gcd/`; picorv32: `tests/designs/picorv32/`
(placed DEF gitignored — `generate_ref.sh` first if absent).
Test-side legs: `cargo test --release -p grus-eda-core --test drt
<name> -- --ignored --nocapture` with `GRUS_DRT_TIMING=1
GRUS_DRT_MEM=1`.

## 1. Baseline (committed, unsteered)

| metric | gcd | picorv32 |
|---|---|---|
| guided / routed / unrouted | 269 / 189 / 80 nets (93 pins) | 6,744 / ~4,607 / 2,137 nets (3,489 pins) |
| probe classes | neg_attach_stub 53, neg_wave 36, geom_pocket 4 | neg_attach_stub 1,539, neg_wave 1,312, geom_met3_bridge 466, geom_pocket 73, neg_wave_obs_frontier 51, neg_wave_unattributed 48, neg_attach_port 0 |
| `iter_prov` | 6153,4534,4438×5,0 (pre-res-hist record; post-merge dev values per golden `cli_lines`) | 349821,263770,235911,233745×4,0 |
| `route_ms` | ~222k (golden-generate, contended-host caveat) | ~3.27M ms nice-0 rerun (recorded 4.13M earlier) |
| peak RSS | 78 MB (`post_route rss=`) | ~1,032 MB |
| route leg wall | seconds–minutes | ~46–135 min (release, `--ignored`) |
| probe leg wall | fast | ~3.8 min probe + route leg |

## 2. Steered legs — what to run

**gcd** (foreground, cheap):

- `test_maze_census`-equivalent steered leg — new `#[ignore]`d
  `test_maze_census_steer` or a `wave_steer: true` shared-leg
  variant (`steps.md` §4): unrouted census, `iter_progress`/
  `iter_prov` series, `route_ms`, digest (record, don't pin).
- `GRUS_DRT_TIMING=1` → `drt: attach` lines now carry
  `steer_paid`/`steer_blocked` — sum over soft iters; this is the
  direct engagement signal (0 ⇒ offers uniform ⇒ steering inert on
  this design).
- `generate_drt_ours.sh gcd` + a `--wave-steer` CLI variant for
  the routed-DEF delta — only needed if posture moves; the
  script's committed form stays unsteered while opt-in.
- `test_unrouted_probe_gcd` steered mirror — probe literals under
  `wave_steer: true` (probe mirrors the flag per `api.md` §6).

**picorv32** (detached, hours — the evidence leg):

- Steered census leg (`test_maze_census_picorv32` variant or CLI
  `drt --wave-steer`): full metric set vs §1. `route_ms` is the
  posture-critical number — the wave's hot loop grew by one array
  read, but *explored radius* can grow where attach prices are
  large; that is what this measures.
- Steered probe re-run (`test_unrouted_probe_picorv32` with
  `wave_steer` mirrored): class-count deltas per RootCause;
  **name any new residual classes, do not smooth them** (spec §3).
  Negotiation share (`neg_*` sum) should fall if steering works;
  `geom_*` should be ~invariant (geometry didn't change).
- `iter_prov`/`iter_progress` tails: steering should reduce
  provisional-attach churn (`prov_painted`/`prov_rejected` down)
  if contested corridors are avoided upstream; watch for herd
  oscillation (§2.4 trigger — a *rising* `iter_prov` tail is the
  named escalation signal, report it, don't hide it).
- Peak RSS (`GRUS_DRT_MEM=1`): `attach_offers`/`attach_w` add
  `O(Σ|attach| + n_nodes)` per attempt — transient, inside the
  existing per-attempt footprint; expect <1% delta, measure anyway.

## 3. Derived quantities to report

- **Negotiation share**: `neg_attach_stub + neg_wave +
  neg_wave_obs_frontier + neg_wave_unattributed` pins before/after,
  per design.
- **Steer engagement**: `steer_paid` total, `steer_blocked` count,
  `foreign_pooled`/`prov_*` deltas from `AttachStats`.
- **Cost**: `route_ms` ratio steered/unsteered per design; per-
  iteration `search=`/`commit=` breakdown under `GRUS_DRT_TIMING`.
- **Determinism**: steered digest at threads 1 vs 8 (pin, not just
  measure).

## 4. Pre-registered decision thresholds (`decision.md` §1)

Default-on candidate requires ALL of:

- picorv32 unrouted nets strictly fewer than 2,137 **or**
  neg-class pins strictly fewer with unrouted nets ≤ baseline;
- gcd unrouted not worse (80 nets / 93 pins baseline);
- picorv32 `route_ms` ≤ ~1.5× baseline (the res-hist step-4 leg
  was 7.7× commit-cost infeasible — this bound is deliberately
  loose enough to allow real steering cost, tight enough to catch
  a hot-loop regression);
- `iter_prov` tail not rising (§2.4 trigger absent);
- determinism + Disabled-inert pins green.

Otherwise: opt-in (`--wave-steer`, default `false`) with numbers
recorded — or unmerged if even opt-in shows route_ms blowup with
no census benefit (the spec's named negative result).

## 5. Probe parity note

`probe_unrouted` gains `wave_steer` and mirrors the route leg's
flag (`api.md` §6). Steered-real + steered-probe isolates foreign
marks cleanly; the class deltas in §2 are computed steered-vs-
steered. Historical literals (unsteered probe) remain the
comparison baseline for "did negotiation share fall" — the
*unsteered* probe on the *steered* unrouted set is also worth one
gcd run to separate "steering rescued pins" from "negotiation
share fell".
