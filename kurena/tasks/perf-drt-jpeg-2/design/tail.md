# tail — negotiation-tail attribution (`bad`/`failed` on the steered baseline)

Rev 1. Spec clause: "`bad`/`failed` series on steered baseline —
attributed to a mechanism or named residual. If the tail is
rip-up/oscillation rather than reach, name which mechanism owns it."

## What the JS/JO legs already show (`--max-iters 2`)

Iter-1 (soft) is **bit-identical JS vs JO** — `bad=43142`,
`failed=1707`, `prov=1326557`, `rounds=116515`,
`pq_pops=2,039,091,198`, `deaths=1707`, `cl_fills=322903`,
`steer_paid=0`, `steer_blocked=0` on both. Iter-2 (hard) diverges
only through steering: JS `route=2426.6`/`pq_pops=5.03 G`/
`steer_paid=533.5 M`/`steer_blocked=8,141` → unrouted **12,647**;
JO `route=2050.3`/`pq_pops=3.55 G` → unrouted **13,707**.

### Mechanism 1 — steer is empirically inert on iter-1

`attach_offers` is `Some` on iter-1 (steer on, `OccMode::Enabled`),
but `steer_paid=0`/`steer_blocked=0` and every work counter is
JO-identical ⇒ the surcharge never changed a pop decision. Two
structural reasons, both verified in code:

- `attach_verdict` counts `Foreign` only for `Occupant::Net|Pin`
  marks; iter-1's snapshot is premarks (`Obs`/`ObsPin`/io-port
  `Pin`) — foreign `Net` marks cannot exist before any commit.
  Offers are therefore `0` (clean admissible) or
  `ATTACH_BLOCK_PRICE` (inadmissible) — and `RelativeMin` with
  `raw_min=0` leaves the table all-zero wherever any clean
  candidate exists.
- With `res_hist_step=0` (shipped default) `res_active=false`, so
  no res-term differentiates offers either.

**Consequence:** steering's entire measured benefit (−1,060
unrouted) is an iter-2+-hard/soft-arm effect — it cannot help
iter-1's collision generation, which is snapshot-blind by design.

### Mechanism 2 — `bad=43,142` is displacer re-queue, not oscillation

`prov=1,326,557` provisional collisions on iter-1 (snapshot
searches cannot see same-iteration commits; `probe_collisions`
catches them at commit). Under `RipupMode::BothParties` (shipped
default) **both parties of every collision re-queue** → 43,142 of
46,568 nets (92.6 %) enter `bad`. `failed=1,707` are iter-1
wave-deaths (snapshot-priced `NoPath`). There is only ONE soft
iteration under `--max-iters 2`, so "oscillation" is not yet
observable — the series needs R3.

### Mechanism 3 — the residual tail is foreign-metal reach, not geometric seal

`unrouted_blockers` (first blocker per failed pin, hard arm):
JS `l1Net=8361 l2Net=1474` foreign `Net` marks dominate;
Obs/ObsPin ≈ 2.6 K; `l3Pin=1`. `unrouted_kinds`:
`NoPath=16613 Unattachable=6106` (pin counts). JO shows the same
shape (`l1Net=8050 l2Net=1354`). So the 12,647-net residual is
predominantly **nets whose wave died against committed foreign
metal on met1/met2** — congestion negotiated as far as hard
pricing + steer allowed — not OBS-sealed pockets and not (mostly)
attach-window failures. Whether further soft iterations keep
shrinking `bad` (converging → reach-bound floor) or plateau
(oscillation → rip-up mechanism owns it) is exactly what R3
measures.

## Attribution plan

### Step 1 — R3 series (`--max-iters 3`, required)

Record per-iter `bad`/`failed`/`prov`/`search`/`commit` plus
iter-3 `hard done`/`hard top`/census. Decision table:

| observation | verdict |
|---|---|
| iter-2 `bad` ≪ 43,142 and iter-3 final unrouted ≪ 12,647 | negotiation still converging — tail is **iteration-starved**, not oscillation; residual = reach floor, mechanism = `BothParties` re-queue volume + hard-priced foreign blocks |
| iter-2 `bad` ≈ 43 K (or grows) and iter-3 final ≈ 12.6 K | **plateau/oscillation** — name the owning mechanism: `BothParties` (default) vs `prov` churn; check whether the same nets re-fail (per-net `fail` lines / `hard top` `bi` overlap iter-2↔iter-3) |
| iter-2 `bad` shrinks but final ≈ 12.6 K | convergence stalled at a **reach floor** — foreign-Net blocker census names congestion; residual = "reach under final occupancy" |

`prov`/`failed` deltas iter-1→iter-2 show whether collision volume
decays with steering active (iter-2 soft searches see foreign
marks → offers nonzero → `steer_paid>0` expected on iter-2 soft —
verify; if `steer_paid=0` again on a soft iter with foreign marks
present, that is itself a finding: offers degenerate under
snapshot occupancy).

### Step 2 — mechanism-isolation legs (budget-gated, opt-in configs — no default change)

Each is a same-session A/B vs R3's iter series; route-affecting,
so evidence is census/wall deltas, never byte-identity:

- **`--max-iters 3 --ripup-mode displacer`** — §2.4: re-queue only
  nets whose commits recorded a foreign hit. If `bad` shrinks
  faster / final unrouted drops, `BothParties` over-queues and
  owns part of the tail.
- **`--max-iters 3 --res-hist-step 4`** — §2 per-resource pricing
  (the K2 sweep pick, currently off). If the tail shrinks,
  resource-price negotiation owns part of it.
- **`--max-iters 3 --no-wave-steer`** — isolates steer's
  iter≥2 contribution to the tail (JO already bounds the
  `--max-iters 2` endpoint).

Run at most the legs budget allows; each completed leg commits its
extract + results.md entry before the next starts.

### Step 3 — optional jpeg unrouted probe (P-leg)

`probe_unrouted` gives `RootCause` classes (NegWave/NegAttach*/
Geom*) per unrouted pin — the definitive reach-vs-negotiation
split. Cost: new `#[ignore]`d test (~1.3 h route + probe over
12,647 nets, par_iter; giant-net rebuilds dominate — est. tens of
minutes). Run **only if** Step 1 leaves the mechanism ambiguous
(e.g., plateau without per-net overlap evidence) — the blocker
census + series may already name it.

## Naming rules

- The tail is "attributed" when `docs/results.md` names: (a) the
  re-queue mechanism owning `bad` volume (`BothParties` default,
  or the measured alternative), (b) the blocker class owning the
  residual (`l1Net`/`l2Net` foreign metal vs Obs/ObsPin vs
  Unattachable), and (c) whether it is iteration-starved,
  plateaued, or reach-floored — with the R3 series as evidence.
- A mechanism-isolation leg that improves the tail stays
  **opt-in** — this ticket may not flip `ripup-mode` or
  `res-hist-step` defaults (spec hard constraint).
- If no leg fits budget, the named residual is: "tail =
  `BothParties` displacer re-queue of 1.33 M iter-1 prov
  collisions → hard-arm foreign-metal wave-deaths
  (`l1Net`/`l2Net`-dominant blocker census); convergence beyond
  iter-2 unmeasured — R3 leg pending" — acceptable only with the
  R3 attempt recorded.

## Files

- `tests/designs/jpeg/` — R3/R4/mechanism-leg extracts
- `crates/grus-eda-core/tests/drt.rs` — optional `test_unrouted_probe_jpeg`
- `crates/grus-eda-core/src/drt/probe.rs` — only if probe leg ships
- `docs/results.md`, `docs/e6-negotiation.md` — attribution entries
