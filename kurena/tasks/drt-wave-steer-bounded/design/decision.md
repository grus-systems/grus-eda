# decision — posture rule and outcome record

Posture is decided by data, not by this document's preference. This
file fixes the decision rule **before** measurement so the outcome
cannot be rationalized after the fact; the Outcome section is filled
from `measurement.md` legs.

## 1. Pre-registered decision rule

Inputs: BG/BP/BO (+conditional BA) per `measurement.md`.

| outcome | condition | posture |
|---|---|---|
| **default-on candidate** | digest parity holds AND census benefit retained AND `route_ms` ≤ 1.5× same-session OFF AND iter tails/pops show flood gone AND determinism + Disabled/wave_steer=false pins hold | flip `wave_steer` default to `true` with `RelativeMin`; re-pin affected goldens/probe shares **by name** in the same commit; `Absolute` remains opt-in escape |
| **opt-in bounded (expected)** | digest parity + census benefit hold but `route_ms` > 1.5× OFF, or any non-cost criterion fails | keep `wave_steer=false` default; shipped steered mode is `RelativeMin` (bounded) so `--wave-steer` is no longer the 2.89× variant; record negative-on-default in `docs/results.md` |
| **negative / mechanism wrong** | BP digest ≠ unbounded steered digest | stop before posture: the route-identity proof failed; fix `attach_surcharge_table`/`extend_once` and re-measure |

The ≤1.5× `route_ms` bound is the standing gate from
`drt-wave-steer-picorv32`; it is **not** waived by the census win.

## 2. What "bounded" buys even if default stays off

Regardless of the flip, `RelativeMin` is the shipped steered
semantics: `--wave-steer` (and `MazeConfig{wave_steer:true}`) now
selects the bounded variant, `--steer-surcharge absolute` reproduces
the unbounded logs. That alone removes the 2.89× trap from the
opt-in path — the mechanism is usable at near-OFF cost for designs
where the user accepts opt-in routing.

## 3. Named contingencies (not pre-authorized)

- **Iteration scoping** — if bounded still >1.5× with digest parity
  holding, the residual flood is mixed-offer (not uniform). Next
  measurement: steer soft iterations only, or a reduced-price hard
  variant, via a small iteration-mask knob. Not implemented unless
  BP data demands it.
- **Windowed steering** — deferred entirely (`model.md` §5):
  arbitrary boundary, benefit risk, and RelativeMin already bounds
  the uniform flood that produced the measurement.
- **Absolute escape removal** — keep indefinitely for reproduction;
  it is the falsification path for the parity claim.

## 4. Outcome (filled after measurement)

- BG leg: **pass** — gcd digest parity `0x9e55ce1b47630d34`,
  census 199/70, `route_ms` 207,850 → 110,407, wave flood gone
  (iter-8 `wave` ≈ OFF-scale); residual is closure-bound.
- BP leg: **pass on identity, fail on cost gate** — picorv32 digest
  `0x8d2f2d7cd8944174` exact parity with unbounded steered,
  census 4,930/1,814 (benefit retained), `route_ms` 4,180,557,
  `pq_pops`=345,281,154, RSS 1,051,312,128 B, probe classes
  identical to Leg ON; iter-8 `wave`=64.6 s (flood gone) but
  `closure`=3,420.7 s dominates.
- BO leg: **complete** — same-session OFF `route_ms` 819,537,
  digest `0x1fd7693db8b786c4` parity with recorded baseline;
  BP/BO `route_ms` ratio **5.10×** > 1.5× gate. Soft-iter search
  times identical between legs ⇒ same host speed; the recorded
  OFF baseline's 3,392,226 was contention-inflated ~4×.
- BD leg (determinism): **pass** — `test_wave_steer_determinism`
  threads 1 vs 8 identical digests under `RelativeMin`.
- Posture: **opt-in bounded** — every non-cost criterion holds,
  but `route_ms` > 1.5× same-session OFF. `wave_steer` stays
  `false` by default; `--wave-steer` now selects `RelativeMin`
  (bounded), `--steer-surcharge absolute` preserves the unbounded
  reproduction path. Residual cost center named: closure
  (`try_pin_paint`) on steered attaches, iter-8 only — the
  iteration-scoping contingency (§3) is the named next
  measurement if a future card wants the census win at lower cost.
- Docs updated: `docs/e6-negotiation.md` §3.4,
  `docs/e6-drt.md`, `docs/results.md`, `docs/status.md`

## 5. Open questions for the implementation card

- Confirm `#[default]` on `SteerSurcharge::RelativeMin` is the
  intended shipped steered mode (bounded) vs. keeping `Absolute`
  default for strict status-quo `--wave-steer`.
- Whether `SlowNet.pops` ships in this ticket (recommended — it is
  the per-net settle-count evidence) or is deferred.
- Whether the gcd `Absolute`-parity ignored test is worth its
  runtime vs. relying on BP digest parity alone.
- Exact clap `ValueEnum` naming (`relative-min` vs `min-relative`).

## Files

- `kurena/tasks/drt-wave-steer-bounded/design/decision.md` — this
  file (outcome section updated post-measurement)
- `docs/results.md`, `docs/status.md` — posture record (implementation)
- `crates/grus-eda-core/src/drt/maze.rs` — `wave_steer` default flip
  **only** if the default-on row is taken
