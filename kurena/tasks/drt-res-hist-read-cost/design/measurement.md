# measurement — record spec (frozen baselines + legs to run)

Two classes of numbers: **frozen** (measured before this ticket,
quoted as baselines of record — never rerun to "confirm") and
**new** (the legs `profile.md` §3 ran on this
branch — pre-fix legs complete/killed per `resume.md` §2,
post-fix legs harvested for entry 2). Every number lands in
`docs/results.md` with machine
context, command, and what was *not* run.

Machine context for every leg: Mac mini M4 (Mac16,10), 10 cores,
16 GB, macOS 27.2.1; release `cargo build --release -p grus-eda`
on this branch; legs sequential where wall matters (sibling
kurena worktrees share the host — contended wall times are
labelled, counts are contention-immune).

Invocation (all legs):

```sh
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef $TLEF --lef $LEF --def <d>.placed.def --guide <d>.guide \
  --out-def <out> --reference <d>.drt.reference.json \
  --no-self-drc [--res-hist-step N]
```

(gcd: `tests/designs/gcd/`; picorv32: `tests/designs/picorv32/`;
PDK paths per `docs/results.md` convention.)

## 1. Frozen baselines of record — do NOT rerun for confirmation

From `docs/results.md` 2026-11-30 (`drt-res-hist`) and the K2
sweep — measured on the **pre-attach-probes base** `d74c342`,
opt-in step-4 evidence only:

| design | config | unrouted | route_ms | iter_prov tail | notes |
|---|---|---|---|---|---|
| gcd | step 0 | 80 | ~112 k | 4438,4438,4438 plateau | `GCD_ROUTE_DIGEST=0xb5e6912dae8f0634` |
| gcd | step 4 | **57** | ~228 k | 4578,5099,4531 — rises above plateau (§2.4 trigger) | the gain this ticket must preserve or honestly regress |
| picorv32 | step 0 | 2137 (post-attach-probes ref) / 1731 (v0.16.1) | ~255 s search iter-2 | 233745×3 plateau | step-0 route itself is current-tree evidence |
| picorv32 | step 4 | — | infeasible: iter-1 commit 7.7× (3799 ms vs 493 ms), iter-2 search >55 min | iter-1 only: 349821 (identical — `pricing()` false until map fills) | pre-attach-probes; first post-merge measurement is this ticket's Leg C |

Also frozen: `GCD_OCC_OFF_DIGEST=0xb774792adf87d13e`, step-0
goldens (`gcd.drt.ours.routed.def`, `*.reference.json`),
`test_unrouted_probe_gcd` literals (80 nets / 93 pins =
53 `neg_attach_stub` + 36 `neg_wave` + 4 `geom_pocket`).

**Caveat carried forward**: every step-4 number above predates
`drt-attach-probes` (v0.16.2) — the merged tree's opt-in behavior
is unmeasured (`drt-res-hist` named residual). Legs A and C are
the first post-merge step-4 measurements; compare against these
as historical context, not as a same-base control. The same-base
control for the gate is **Leg B** (this branch, step 0).

## 2. New legs — this branch

> **Status @ `fd108d0` + running processes** (see `resume.md` §2
> for the full table): Leg A pre-fix complete; Leg B pre-fix
> **killed mid-iter-2** (partial only); Leg C pre-fix killed per
> criteria (the profile); post-fix legs `gcd.s0fix`/`gcd.s4fix`/
> `pico.s0fix` **complete**, `pico.s4fix` **still running**
> (PID 20575, detached — poll `/tmp/rescost/pico.s4fix.log`,
> kill policy in `resume.md` §3). The post-fix step-0 leg
> (`pico.s0fix`) is the same-binary comparator the gate uses.

### Leg A — gcd `--res-hist-step 4`, full (pre-fix, then post-fix)

- Pre-fix run: validates counters on a finishing leg; first
  post-attach-probes step-4 gcd measurement (unrouted census,
  `route_ms`, `iter_prov` tail, RSS vs the frozen step-0 column —
  note base moved, so the honest comparison is vs a step-0 leg
  *if time permits*; otherwise vs frozen numbers labelled
  pre-attach-probes).
- Post-fix run (ran — `resume.md` §2): the gain-preservation
  check; gcd unrouted 80→57 preserved, DEFs byte-identical.

### Leg B — picorv32 step-0, full (~45–55 min, once)

The acceptance baseline AND counter baseline. Records `route_ms`,
unrouted census, `iter_prov` tail, peak RSS (`drt: mem post_route`),
plus `pops`/`ecalls` counts — the comparison column for every
step-4 leg. Runs **before** Leg C so the step-0 wall is fresh on
this binary.

### Leg C — picorv32 `--res-hist-step 4`, bounded + sampled (the profile)

Pre-fix: bounded per `profile.md` §3 (wait for `drt: iter 1`,
`sample $PID 60` ×2–3 during iter-2, kill per criteria). Post-fix:
the acceptance leg — must complete; same counters now measure the
fixed read side.

### Leg D (conditional) — gcd step sweep {2,4,8}

Only if the chosen fix moves the cost model (R2a quantum, R3a
cap, R3c). One leg per step on gcd; picorv32 stays at step 4.

### Leg E (conditional) — determinism spot-check

`--threads 1` vs `--threads 8` gcd step-4 DEF sha256 — only if a
fix touches shared state beyond per-attempt/per-`&ResHist`
scope (R1 memo is per-attempt; dense store stays behind the
snapshot). Skip with reason recorded if nothing shared moved.

## 3. What each leg must record

Per `docs/results.md` convention: date, design, config, machine
context, command (verbatim), `route_ms`, `search=`/`commit=` per
iteration (`GRUS_DRT_TIMING`), unrouted census, `iter_prov`
series + tail-3, peak RSS, route digest where emitted, counter
table (Legs A–C), `sample` collapsed stacks (Leg C pre-fix),
kill wall time + last cumulative counters (if killed), and
explicit "not run" notes. Killed/partial legs are labelled —
never rounded up to completed.

## 4. Identity proofs (run on the final binary, not per leg)

- `cargo test --workspace --profile verify` — digest pins
  (`GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`, probe literals,
  `test_res_hist_step_divergence`, determinism tests).
- Release spot-check: `generate_drt_ours.sh gcd` + `git diff` on
  `gcd.drt.ours.routed.def` — step-0 byte-identity at DEF level.
- If the default flips (decision card approved): regenerate
  goldens via the committed scripts as written, never by hand.

## Files

- `docs/results.md` (the record this spec feeds)
- `kurena/tasks/drt-res-hist-read-cost/design/`
