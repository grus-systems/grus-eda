# e7-antenna-refresh: regenerate ours routed DEFs and refresh the antenna surface

`docs/e7-drc.md` §20 names the stale item: the
`picorv32.drt.ours` **antenna surface is untested** — its routed
DEF is gitignored and was never regenerated after the E6 gate
closed, and the committed `picorv32.drt.ours.reference.json`
records only OpenROAD's side (115 net / 184 pin violations; the
spec text quoting 106/152 is stale). Since then the router
changed substantially (wave-steer default, negotiation
mechanisms, B1 `extend_clean_miss`, preset) — the ours-side
antenna numbers on the *current* default-posture route are
unknown.

`tests/designs/check_drt_ours.sh <design>` already does the
whole job: it reads `<d>.drt.ours.routed.def` (produced by
`generate_drt_ours.sh`), runs the Magic `drc(full)` sequence +
`check_antennas -verbose` inside the librelane container, and
assembles `<d>.drt.ours.reference.json` (ours/placed/sanity
Magic surfaces + antenna block + `ours_router` verdict).

## Goal

1. **Regenerate both ours routed DEFs at HEAD** (release build,
   default posture — the `generate_drt_ours.sh` contract:
   `OccMode::Enabled`, `MAX_ITERS = 8`, wave-steer on, no extra
   flags):
   - `gcd` — cheap leg;
   - `picorv32` — the emit is a **multi-hour detached leg**;
     run it detached on the host with the release binary, never
     inside the container (script convention). If wall-clock is
     prohibitive, `--verify` is NOT required — record which
     verify arms ran.
2. **Run `check_drt_ours.sh gcd` and `check_drt_ours.sh
   picorv32`** in the container; commit the regenerated
   `<d>.drt.ours.reference.json` files (gcd's is committed;
   picorv32's is committed too — check git status of both).
3. **Record the antenna comparison**: ours antenna violations
   (net/pin counts + per-net join vs `antenna_per_net` where
   comparable) vs OpenROAD's committed numbers, in
   `docs/results.md` — including whether ours is better/worse
   and by how much. Also refresh the Magic `lef_expressible`
   surface if it moved (the routed DEF changed → findings can
   move; the pinned `met1.2` residual class is expected).
4. **Update `docs/e7-drc.md` §20**: replace the "antenna surface
   untested" residual with the measured numbers; fix the stale
   106/152 spec-text note if it is still quoted.

## Phase B — none

Measurement + artifact regeneration only. If the antenna
numbers reveal a *correctness* problem (e.g. ours antenna
violations explode vs OpenROAD), that is a finding to record
and name — do not fix the router in this ticket.

## Measurement / constraints

- Determinism: `generate_drt_ours.sh --verify` on gcd (cheap)
  proves byte-determinism; for picorv32 record whether verify
  ran.
- `check_drt_ours.sh` is the authoritative e2e gate — its
  assertions must stay green or the delta must be explained
  per-rule/per-net (the `drc_posture_diff.py` tooling exists
  for DEF-vs-DEF diffs if needed).
- `cargo test --workspace --profile verify` + clippy green.
- Version bump iff shipped output changes (expected: none —
  artifact/docs refresh only).

## Files

- `tests/designs/gcd/gcd.drt.ours.routed.def` (committed —
  regenerate only if bytes differ; if identical, no diff)
- `tests/designs/gcd/gcd.drt.ours.reference.json`
- `tests/designs/picorv32/picorv32.drt.ours.routed.def`
  (gitignored — regenerated on disk)
- `tests/designs/picorv32/picorv32.drt.ours.reference.json`
- `tests/designs/*/runs/drt-ours/` logs (gitignored artifacts)
- `docs/results.md`, `docs/e7-drc.md`, `docs/status.md` (E7 row)
- `kurena/tasks/e7-antenna-refresh/design/` — run record
