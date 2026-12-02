# decision — posture record: default-on taken

This ticket *is* the posture decision deferred by
`drt-wave-steer-bounded/design/decision.md` §1. That file
pre-registered the rule **before** measurement; this file records
which row the data landed on.

## 1. The pre-registered rule and its inputs

`drt-wave-steer-bounded/design/decision.md` §1:

> **default-on candidate** — digest parity holds AND census benefit
> retained AND `route_ms` ≤ 1.5× same-session OFF AND iter
> tails/pops show flood gone AND determinism + Disabled/
> `wave_steer=false` pins hold → flip `wave_steer` default to `true`
> with `RelativeMin`; re-pin affected goldens/probe shares **by
> name** in the same commit; `Absolute` remains opt-in escape.

Status of each input at decision time:

| criterion | evidence | verdict |
|---|---|---|
| digest parity | steered digests bit-identical through `drt-closure-cost`: gcd `0x9e55ce1b47630d34`, picorv32 `0x8d2f2d7cd8944174`; OFF `0x1fd7693db8b786c4` unchanged | **holds** |
| census benefit retained | picorv32 steered 4,930 routed / 1,814 unrouted vs OFF 4,607 / 2,137 (−15.1 % unrouted); gcd 199/70 vs 189/80 | **holds** |
| `route_ms` ≤ 1.5× same-session OFF | CS/CO `route_ms` ratio **1.092×** (post-closure-fix; was 5.10× pre-fix — residual was iter-8 `closure`, now output-invariant) | **holds** |
| flood gone | iter-8 `wave` at OFF-scale; `pq_pops` bounded (BG/BP legs) | **holds** |
| determinism + Disabled/`wave_steer=false` pins | `test_wave_steer_determinism` threads 1v8 green (BD leg); `GCD_OCC_OFF_DIGEST`/`GCD_ROUTE_DIGEST` inertness pins green every run | **holds** |
| scale evidence | jpeg JS/JO `--max-iters 2`: `route_ms` 1.103×, unrouted −7.7 % (12,647 vs 13,707), `steer_paid`=533,528,576 | **holds, scoped** — early-iteration picture at 43 k-net scale; the `--max-iters 2` limitation stays named in `docs/results.md`/`status.md` |

**Outcome: the default-on row is taken.** `wave_steer` ships `true`
with `RelativeMin`; `Absolute` remains the unbounded reproduction
escape (`--steer-surcharge absolute`); the new `--no-wave-steer`
opt-out reproduces the pre-flip OFF route byte-identically.

## 2. Library vs CLI default — recorded

`model.md` §1: **`MazeConfig::default().wave_steer` flips to
`true`** — the pre-registered rule names the `maze.rs` default
flip, `Default` is the shipped-posture carrier for every knob, and
the shared test legs are built on it. CLI-only default rejected:
it would create the codebase's only CLI/library divergence and
leave `leg_for` measuring a non-shipped route.

## 3. Spec discrepancy recorded

`spec/goal.md` lists `0x9e55ce1b47630d34` among "the old OFF
digests". That value is the **steered** gcd digest; the OFF gcd
digest is `0xb5e6912dae8f0634` (`GCD_ROUTE_DIGEST` pre-flip). The
design pins the correct mapping (`model.md` §2) — the opt-out
reproduces `0xb5e6912dae8f0634`/`0x1fd7693db8b786c4`. No pin is
written to the spec's mislabeled value; acceptance is judged on
the byte-identity property, which the M2 leg verifies directly.

## 4. Version decision

`0.17.9` → **`0.18.0` (minor)**, same commit as the flip. AGENTS §5:
"While in 0.x, features and bug fixes bump `patch`; breaking
changes bump `minor`." Flipping the shipped default changes CLI
output for identical argv and changes `MazeConfig::default()`
consumer behavior — a breaking change, so minor. (Kurena
precedent bumps patch per ticket, but none flipped a shipped
default; `drt-wave-steer-bounded` changed opt-in *flag* semantics,
not the default.) Recorded here so the bump is a decision, not a
habit.

## 5. Named residuals / non-goals

- jpeg evidence is `--max-iters 2` — early-iteration engagement at
  scale, not the full route; named in `docs/results.md` and
  `docs/status.md`.
- picorv32 `*.drt.ours.*` golden stays the pre-flip OFF route unless
  the optional M5 leg regenerates it — state named in
  `docs/results.md`.
- `Absolute` stays available indefinitely as the unbounded
  reproduction escape (bounded `decision.md` §3).
- `ripup`/`res_hist_step` defaults untouched — separate posture
  decisions.

## Files

- `kurena/tasks/drt-wave-steer-default/design/decision.md` — this
  file
- `docs/results.md`, `docs/status.md` — posture record (Step 3)
