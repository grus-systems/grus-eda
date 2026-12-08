# Instrumentation — ephemeral patches (reverted unless Phase B ships)

Phase A prefers committed data and `--json` outputs. Instrumentation
is needed only where a leg can't see the quantity. Every patch here
is ephemeral: applied for legs, reverted before landing
(`git status` clean of `crates/` is an acceptance gate). If Phase B
ships a fix, only the fix diff lands — instrumentation never does.

## A. Item-1 dump leg (conditional)

**Trigger**: only if O-pico's `total_w` diverges from
1.4380144e-2 W (cap-96 operating point moved) — otherwise the
committed `trajectory.tsv` `s96` rows already are the shipped
values and no dump is needed.

**Patch**: re-apply the `n7ag-instr`/`n7it-instr` patch family
(`kurena/tasks/n7-cyclic-iterate/design/instrumentation.md` —
`GRUS_MODEL_DUMP` prefix emitting `traj.tsv`/`census.tsv`/
`nets.tsv`/`summary.txt`). Run `power` on picorv32 with the dump
enabled at the shipped cap; join final `.nets.tsv` rows to the
manifest + golden exactly as `n7-cyclic-iterate/design/
measurement.md` §4. Revert after.

## B. Microbench residual printer (items 2–3)

**Purpose**: exact per-session, per-group `(ours − golden)/golden`
residuals for the committed power tests — the AP3 precedent
("temp-instrumented run of the committed test").

**Patch**: in `crates/grus-eda-core/src/power.rs` test module,
inside the group-assert loop of
`test_activity_defaults_mba_matches_opensta` /
`test_when_power_mbw_matches_opensta` /
`test_saif_power_mb_matches_opensta`, add a temporary
`eprintln!("{sess} {group} {col} {ours:.6e} {golden:.6e}")`
before each assert (or a single summary print after the loop).
Run `cargo test -p grus-eda-core --lib power -- --nocapture`,
record the table in `docs/results.md`, revert.

No assertion bounds change; this is print-only.

## C. Item-5 ours-side `when`-weight visibility (conditional)

**Trigger**: only if O-mbwu's JSON doesn't expose enough to
attribute `u_t`'s internal_w to specific `when` blocks (the JSON
carries group totals + per-instance watts; `eval_when` internals
are not printed).

**Patch**: ephemeral `eprintln!` in `power.rs` `eval_when` (or
the `when`-block accumulator) printing `{cell} {literal_net}
{weight}` for `u_t` during the mbwu run — enough to state ours'
weight per block verbatim for the census. Revert after.

If the group-level internal_w already discriminates the
hypotheses (it should — the `when:"A"`/`when:"!A"` blocks carry
the TE_B-related share), skip this patch entirely.

## D. Item-1 Stage-2 adaptive-cap knobs (conditional)

**Trigger**: only if `preregistration.md` item-1 Stage-1 finds a
candidate per-net freeze rule surviving trajectory observability.

**Patch**: extend the `GRUS_CYCLIC_*` env family in
`activity.rs` with the selected rule (e.g.
`GRUS_CYCLIC_FREEZE_REL` / `GRUS_CYCLIC_FREEZE_PATIENCE` — exact
knobs named when Stage-1 picks the rule). The iterate loop gains
per-candidate freeze state; frozen candidates stop updating but
still feed downstream reads (Gauss-Seidel semantics preserved —
a frozen net is a constant source, not removed).

**Legs**: picorv32 `power --json` ×2 `cmp` per knob setting +
the per-pin band join (needs patch A's dump too — compose both
patches, record the composed diff). Measure: 32-pin in-band count
vs cap-96's 29/32, `inst_feed_total_w` vs 1.4380144e-2, gcd
control leg (`O-gcd-0` rerun — must stay bit-identical or
within its documented class; gcd converges at 34 sweeps so a
sweep-cap rule should be a no-op there — *verify*, don't assume).

Revert everything after legs.

## Revert protocol

```sh
git diff > /tmp/n7rs-instr.patch   # after each patch compose
git apply -R /tmp/n7rs-instr.patch # or git checkout -- <files>
git status --short                # crates/ clean
git diff --stat                   # confirm
```

Record patch sha256 + line counts in `docs/results.md` (the
n7-cyclic-* precedent).

## Files

- `crates/grus-eda-core/src/activity.rs` — ephemeral patches A/D
  only, always reverted.
- `crates/grus-eda-core/src/power.rs` — ephemeral patches B/C
  only, always reverted.
- `/tmp/n7rs-instr.patch` — composed patch record (ephemeral).
