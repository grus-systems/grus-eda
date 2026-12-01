# measurement — leg plan, metrics, thresholds, artifacts

Everything below is plan-of-record; numbers land in `docs/results.md`
as legs complete. Machine context (all prior legs, same host class):
Mac mini M4, 10 cores, 16 GB; release `cargo build --release`.
Sibling kurena worktrees have historically shared this host —
`route_ms`/RSS/wall carry the contended-host caveat; deterministic
counts do not.

## 1. Baseline (committed pins — the OFF comparison floor)

| metric | picorv32 unsteered (pinned) |
|---|---|
| guided / routed / unrouted | 6,744 / ~4,607 / **2,137 nets** (3,489 pins) |
| probe classes | `neg_attach_stub` 1,539, `neg_wave` 1,312, `geom_met3_bridge` 466, `geom_pocket` 73, `neg_wave_obs_frontier` 51, `neg_wave_unattributed` 48, `neg_attach_port` 0 |
| negotiation share | 2,950 / 3,489 = **84.6 %** |
| `iter_prov` | 349821,263770,235911,233745×4,0 |
| `route_ms` | ~3.27M ms nice-0 rerun (4.13M ms earlier build) |
| peak RSS | ~1,032 MB (`post_route rss=`) |
| route leg wall | ~46–135 min release; probe adds ~3.8 min |

The OFF leg below re-measures the wall-time metrics on this tree —
the deterministic counts must reproduce the literals exactly (a
free regression check on the merged build).

## 2. Legs

Precondition once: `cargo build --release -p grus-eda` and
`cargo test --release -p grus-eda-core --test drt --no-run`
(test binary fresh; placed DEF present —
`tests/designs/picorv32/generate_ref.sh` first if absent).

### Leg G — gcd steer smoke (~30–50 min, foreground or short detach)

```
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  cargo test --release -p grus-eda-core --test drt -- \
  test_maze_census_steer_gcd test_unrouted_probe_gcd_steer \
  --ignored --nocapture
```

(Test-name filters go after `--` — libtest accepts several;
cargo's own `TESTNAME` positional takes only one. Verify the pair
with `-- --list` first if unsure.)

One process ⇒ `GCD_STEER_LEG` shared: ONE steered route serves
census + probe + crosstab. Verifies the shared-leg refactor and
the probe mirror end-to-end before picorv32 hours are committed.
Expect the recorded gcd shape: routed ~199 / unrouted ~70,
`steer_paid=steer_blocked=0` on soft iters, hard-iter flood.

### Leg ON — picorv32 steered (hours — THE gating leg)

```
nohup env GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  cargo test --release -p grus-eda-core --test drt -- \
  test_maze_census_steer_picorv32 test_unrouted_probe_picorv32_steer \
  --ignored --nocapture \
  > tests/designs/picorv32/runs/picorv32.wave-steer.on.log 2>&1 &
disown
```

One process ⇒ `PICORV32_STEER_LEG` shared — ONE steered route
serves everything. **Never split into two invocations** (two
multi-hour routes). Monitor via `tail -f` on the log: `drt:
iter`/`drt: attach`/`drt: mem iter=` lines stream per completed
iteration; `drt:   net[…]` lines stream intra-iteration progress
(el >500 ms or every 500th net). The prior census leg died at
~85 min when its session ended — `nohup`+`disown`+file redirect
is mandatory; verify the process survives (`pgrep -f 'test drt'`).

### Leg OFF — picorv32 control (~50–95 min, after ON finishes)

```
nohup env GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  cargo test --release -p grus-eda-core --test drt -- \
  test_unrouted_probe_picorv32 test_maze_census_picorv32 \
  --ignored --nocapture \
  > tests/designs/picorv32/runs/picorv32.wave-steer.off.log 2>&1 &
disown
```

One process ⇒ `PICORV32_LEG` shared. Literal asserts inside the
tests re-verify the unsteered route on this build; `ms=`/`rss=`/
iter series are the same-session A/B denominators.

### Legs S — gcd sweep (conditional; ~10–20 min each, sequential)

Only if ON shows census signal (§4). `B ∈ {4096, 16384, 65536,
1048576}` (2^12/2^14/2^16/2^20; 2^16 control re-run same-session
for a fair ratio — the recorded steered gcd leg was heavily
contended):

```
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef "$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef  "$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef" \
  --def  tests/designs/gcd/gcd.placed.def \
  --guide tests/designs/gcd/gcd.guide \
  --out-def tests/designs/gcd/runs/drt-ours/gcd.drt.wave-steer.b<B>.def \
  --no-self-drc --wave-steer --attach-block-price <B>
```

(`--reference` omitted — sweep legs are not golden runs; `runs/`
is gitignored scratch.) PDK paths per `generate_drt_ours.sh`
(`PDK_ROOT` default `~/.ciel`). Metrics per point: routed/unrouted
(`guided=` line), `route_ms`, `iter_progress`/`iter_prov`,
`drt: attach` steer sums, `post_route rss=`.

Downward is the informative direction (the gcd postmortem: cost =
hard-iter all-BLOCK frontier ⇒ flood radius ∝ B). 2^20 is a
single upper probe; if 4096 already inverts ordering (blocked
attach cheaper than admissible scores ~10²–10³) record it and stop
downward — do not sweep below the admissible-score floor without
evidence (`model.md` §2 bound).

### Leg C — picorv32 confirm at B* (conditional; hours)

Only if S produces a pick `B* ≠ 65536` that gcd shows non-inferior
census at materially lower `route_ms`. The `GRUS_DRT_BLOCK_PRICE`
sweep leg (`api.md` §3) — one route + probe + crosstab at B*.
If `B* == 65536`, Leg ON already IS the confirm — skip.

## 3. Detached-execution rules (all legs)

- Build before launch; never let a multi-hour leg die on a
  compile. `nohup … > log 2>&1 & disown`; stdin `</dev/null`.
- Full logs live in `tests/designs/picorv32/runs/` (gitignored).
- **Commit per completed leg**: filtered extract →
  `tests/designs/picorv32/picorv32.drt.wave-steer.{g,on,off,b<B>}.log`
  (`grep -v 'drt:   net\['` if the full log exceeds ~10 MB — keep
  `net[…]` lines when they fit, they are the flood evidence) +
  dated `docs/results.md` subsection. Then start the next leg.
- Legs are sequential. ON → OFF → (conditional) S → (conditional) C.

## 4. Metrics per leg (what gets recorded)

| metric | source | ON vs OFF comparison |
|---|---|---|
| unrouted census | `guided=/routed=/unrouted=` print; per-net `unrouted` block | strict improvement = signal |
| probe classes | `probe_report_lines` table + `class_counts` | neg-share delta; new classes named |
| crosstab | `attach_crosstab_lines` cells + skip sums | refusal mix under steering |
| `route_ms` | `ms=` print (leg `route_ms`) | ratio vs same-session OFF; ~1.5× bound (§5) |
| `iter_prov`/`iter_progress` | printed series | tails; rising prov tail = §2.4 trigger — report, don't hide |
| peak RSS | `drt: mem post_route rss=` | delta vs OFF |
| steer engagement | `drt: attach iter=N … steer_paid/steer_blocked` | soft-iter nonzero = real steering (gcd was 0/0 — hard-iter only) |
| digest | `digest={:#x}` print | record, don't pin (sweep moves it) |

## 5. Pre-registered decision thresholds (`decision.md` §1)

Default-on candidate requires ALL:

- picorv32 steered unrouted nets **< 2,137** OR neg-class pins
  **< 2,950** with unrouted nets ≤ 2,137;
- gcd steered not worse than its recorded 199/70 (vs 189/80
  unsteered);
- picorv32 `route_ms` ≤ ~1.5× the same-session OFF leg;
- `iter_prov` tail-3 not above OFF tail;
- `test_wave_steer_disabled_inert` + fixture pins green.

Given gcd measured ≥16×, the `route_ms` bound is expected to fail
— that outcome still yields **opt-in** (status quo, numbers
recorded). Opt-in→default flip additionally requires a swept
`B*` that meets the bound on BOTH designs with census benefit —
then the shipped `attach_block_price` default may move to `B*`
(recorded pick, `res_hist_step` precedent: pick named, default
justified by evidence).

**Negative result** (valid per spec): ON leg infeasible within the
checkpoint bound, or strictly worse census at prohibitive cost, or
`steer_paid=steer_blocked=0` everywhere (mechanism inert at
picorv32 scale). Record numbers; posture stays opt-in with the
negative evidence named; bounded-cost variant remains the
follow-up ticket.

## 6. Checkpoint / kill bound

Leg ON has no intra-route checkpoint (route returns only at end).
Pre-registered bound: **48 h wall**. Rationale: gcd ratio ⇒
~15–24 h expected; picorv32's 27× larger unrouted population could
push the hard-iter flood past that — 48 h covers ~50× baseline
with contention margin. Monitor via the streamed lines; if the
bound is hit with the hard iteration incomplete, kill, record the
last completed iteration's `bad/failed/search=/commit=` lines +
`net[…]` tail as the partial record, and treat as infeasible-at-
shipped-B. Fallback then: run Leg C directly at the smallest gcd-
swept `B` that held census (a smaller B shrinks the flood radius
— it is the only knob that can rescue feasibility), or record
the negative result if even that is unjustified. The decision is
made at measurement time with the partial data in hand — named
in `decision.md` §3.

## 7. Sweep decision rule (Leg S → pick)

Pick `B*` = smallest price whose gcd census is not worse than the
65536 control (routed ≥ 199-equivalent, unrouted ≤ 70) **and**
`route_ms` improves materially (>20 % below control). If no point
beats control on both, `B* = 65536` (status quo) — record the
flat/negative sweep honestly. Ties → smaller B (cost wins ties;
steering strength is the thing being bought).
