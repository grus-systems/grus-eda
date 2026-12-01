# measurement — legs, metrics, thresholds, kill bounds

Honest A/B posture for `drt-wave-steer-bounded`. Same-session means
same build, same host session, sequential legs — never concurrent
(shared-machine timing is recorded, not smoothed). Deterministic
counts are exact; `route_ms`/RSS/wall carry the contended-host
caveat in every entry.

## 1. Recorded baselines (do not rerun unless a leg demands it)

| leg | unrouted | route_ms | digest | notes |
|---|---|---|---|---|
| picorv32 OFF | 2,137 nets / 3,489 pins | 3,392,226 | `0x1fd7693db8b786c4` | same-session denominator for unbounded ON |
| picorv32 steer ON (unbounded) | 1,814 nets | 9,795,082 (2.89×) | `0x8d2f2d7cd8944174` | `steer_paid=92,536,832 steer_blocked=1,412`; rss 938,803,200 B; iter series identical to OFF |
| gcd steer (unbounded, test smoke) | routed 199 / unrouted 70 | 207,850 | `0x9e55ce1b47630d34` | `steer_paid=4,915,200 steer_blocked=75` |
| gcd price sweep | census flat | 123,472–207,850 | — | `steer_paid` ∝B; blocked set price-invariant |

Slow-net evidence for the structural bound: picorv32 hard-iter
`net[4958]` 1,853 nodes/3,467 edges/4 pins = 4,318.9 s;
`net[4593]` 1,192,719 nodes = 1,157.5 s — frontier dynamics, not
graph size.

## 2. Leg plan

| leg | tests (one process each) | est. wall | gate |
|---|---|---|---|
| **BG** gcd bounded smoke | `test_maze_census_steer_gcd` + `test_unrouted_probe_gcd_steer` | minutes–tens of min if bound holds | digest == `0x9e55ce1b47630d34`, unrouted 70, `pq_pops` ≈ OFF not ON |
| **BP** picorv32 bounded ON | `test_maze_census_steer_picorv32` + `test_unrouted_probe_picorv32_steer` | expected ≈ OFF + offer-table build; **kill at 6 h** | census 1,814-equivalent, `route_ms` ≤ 1.5× same-session OFF, iter tails, RSS, probe classes |
| **BO** picorv32 OFF control | `test_unrouted_probe_picorv32` + `test_maze_census_picorv32` | ~50–95 min | same-session denominator; literals re-verify OFF pins |

Order: **BP → BO** sequential (bounded ON is the gating unknown;
if it fails the bound we learn early). gcd BG may run before BP —
it is cheap and validates digest parity first. Conditional legs:

- **BA** `Absolute` vs `RelativeMin` parity — gcd-only ignored test
  (or two CLI legs) **only if** BG/BP digest ≠ unbounded steered
  digest, or for spot verification. picorv32 absolute re-run is
  almost certainly unnecessary (would cost ~3 h).
- **Contingency hard-off** — soft-only / reduced-price hard steer
  variant: evaluated with data **only if** bounded still misses
  ≤1.5× with digest parity holding. Requires a small iteration-mask
  knob not in this design's default surface; named here so the
  fallback is a measurement, not a guess.

## 3. Metrics recorded per leg

- unrouted census: nets + pins (exact);
- `route_ms` and per-iteration `ms` (contended caveat);
- `iter_progress` / `iter_prov` series — must equal OFF leg;
- `phases.pq_pops` per iteration and per-net `SlowNet.pops` +
  `elapsed_ms` under `GRUS_DRT_TIMING=1` — the settle-count evidence
  for the structural bound;
- `steer_paid` / `steer_blocked` — raw, must be comparable to
  unbounded for the same winner set;
- peak RSS (`/usr/bin/time -l` or the leg's existing reporter —
  same method as prior legs);
- probe: class counts, negotiation-share delta vs OFF,
  clean-vs-immovable crosstab (`drt::probe` output);
- route digest + `RouteDb` digest where printed.

## 4. Thresholds (posture inputs for `decision.md`)

Default flip / default-on requires **all** of:

1. BP digest == unbounded steered `0x8d2f2d7cd8944174` and census
   benefit retained vs same-session BO (unrouted reduction, not
   just parity);
2. `route_ms` ≤ 1.5× same-session OFF `route_ms` (the standing
   bound);
3. iter tails (`iter_progress`/`iter_prov`) and per-iter `pq_pops`
   show the flood gone — hard-iter pops ≈ OFF-scale, not
   ON-scale;
4. determinism (threads 1 vs 8) and `OccMode::Disabled` /
   `wave_steer=false` digest pins hold;
5. probe negotiation-share delta recorded (benefit or honest
   no-change), RSS recorded.

If 1 holds but 2 fails → the bound is real but insufficient;
posture stays opt-in and the contingency (iteration scoping) is the
named next measurement. If 1 fails → stop: the normalization changed
a winner; fix the mechanism before any posture talk.

## 5. Kill bounds and artifact discipline

- BP wall-clock kill: **6 h**. Expected ≈ OFF + offer-table build
  (~1–1.5 h); unbounded was 2.89× (~2.7 h route + probe). Exceeding
  6 h means the structural argument failed in practice — kill,
  record partial artifacts, run contingency evaluation.
- Commit **per completed leg**: filtered log extract to
  `tests/designs/picorv32/picorv32.drt.wave-steer-bounded.<leg>.log`
  (and gcd equivalent), plus a dated `docs/results.md` subsection —
  before starting the next leg. Full logs stay under gitignored
  `runs/`; never lose finished work to a driver timeout.
- No silent skips; every leg prints its command, host, and caveat.

## Files

- `tests/designs/gcd/gcd.drt.wave-steer-bounded.<leg>.log` — leg BG artifacts
- `tests/designs/picorv32/picorv32.drt.wave-steer-bounded.<leg>.log` — legs BP/BO(+conditional)
- `docs/results.md` — dated entries per completed leg
- `kurena/tasks/drt-wave-steer-bounded/design/` — this file;
  `decision.md` consumes the numbers
