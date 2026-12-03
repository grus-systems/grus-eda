# docs — records to update

## `docs/results.md` — append entries (the comparison log)

One entry per leg, following the established format (date, design,
config, our value, reference/previous value, runtime, verdict):

1. **Census instrumentation entry** — note the new `drt: mem`
   fields and that they're observational; gcd M0 numbers as the
   sanity sample.
2. **M1 attribution entry** — picorv32 s4 displacer, instrumented:
   per-iter `drt: mem iter=` rows (new fields), the vmmap zone
   split, phys_footprint curve, named dominant term(s), decision-
   table row(s) fired. If killed at the footprint ceiling, record
   the ceiling and last completed iter exactly as the 2026-12-03
   entry did.
3. **Per-fix entries** — one line per fix commit: what changed,
   gcd parity result (unrouted/digest/route_ms), footprint delta
   on the re-run leg if measured.
4. **Post-fix picorv32 entry** — final: iters completed, final
   unrouted census, peak phys_footprint, route_ms, DEF extract
   committed under `tests/designs/picorv32/` (`.log`/`.def`
   convention — DEF only if small; the routed DEF for picorv32 is
   large, so commit the extract + sha256, per AGENTS §2 "commit
   the exact reproduction script/command instead" for >1 MB).

If the outcome is a documented RAM floor rather than completion,
the entry must state the floor measurement (which field, which
iter, what bound) — "we stopped at X GB because Y" is a result,
"it was still big" is not.

## `docs/e6-drt.md` — §7 resident footprint paragraph

Extend the existing paragraph (≈L1048–1083): add the new census
fields to the `GRUS_DRT_MEM` description, the `commit i/N`
throttled lines, `attempt_hi_run`, `resmap`/`map_est`, and — after
the fix lands — the post-fix measured bounds (e.g. "picorv32 s4
peak footprint X GB, iter-8 census reached" or the named floor).
Keep the historical measurements; append, don't rewrite.

## `docs/status.md` — only if posture changes

The DRT section's known-gaps/posture lines: if s4+displacer goes
from "memory-blocked at iter 6" to "completes on 16 GB" (or to a
documented floor), update that line. If nothing about default
posture changed, leave status.md alone — this ticket does not
make s4 a default.

## Committed extracts (git, not runs/)

Per the `.log` convention already used (`picorv32.drt.*.log`
files at `tests/designs/picorv32/` root are committed extracts):

- `tests/designs/gcd/gcd.drt.res-hist-mem.s4.log` — M0 extract:
  emit census + `drt: mem post_*` + `drt: res` lines.
- `tests/designs/picorv32/picorv32.drt.res-hist-mem.{m1,postfix}.log`
  — extract ONLY the `drt: mem iter=`/`drt: res iter=`/`drt:
  phases`/`drt: mem commit`/emit-census lines (grep the raw log),
  not the full multi-MB raw output.
- DEF digest: record `route_digest`-equivalent evidence — for CLI
  legs the DEF bytes' sha256 plus the unrouted census is the
  comparable artifact (route_digest is a library function; the
  tests pin it, the leg pins the DEF sha256).

## Commit/message conventions

- Conventional Commits, English, imperative (`feat:`/`fix:`/
  `docs:`/`test:`/`refactor:`/`chore:`).
- Version bump rides in the same commit as the functional change
  (step 1's census commit bumps 0.18.4→0.18.5; if the ticket's
  commits all land before any merge to `dev`, no further bumps —
  if a prior ticket merges mid-flight, re-bump).
- Agent trailer per AGENTS §5.
- `docs/results.md` entries land in the same commit as the leg
  extract they describe (or the immediately following docs commit
  if the leg finishes after the code commit — never leave a leg
  unrecorded).
