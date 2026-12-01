# merge — integration notes

> **Status @ `fd108d0`:** no mid-ticket dev merge happened; the
> checkpoint is one commit on `kurena/drt-res-hist-read-cost`.
> Still owed at merge: the `Cargo.toml` patch bump (standalone
> `chore:` per `steps.md` R1) and the doc updates (`steps.md`
> R3). Dev siblings (`drt-displacer-ripup` etc.) are still
> in-flight — conflict surface unchanged.

Branch `kurena/drt-res-hist-read-cost` is cut from dev@`9319326`
(post-`drt-res-hist` v0.17.0, post-`drt-attach-probes` v0.16.2 —
the res-hist mechanism and attach-probes are both already in the
base, so unlike `drt-res-hist` there is no mid-flight dev merge
scheduled). This file exists for the two integration questions
that remain: what happens if dev moves mid-ticket, and what the
final merge to dev looks like.

## If dev moves mid-ticket

Merge dev in with a merge commit (kurena convention — never
rebase the pushed chain). Likely-touching siblings, all currently
in planning stage (design docs only, no code landed as of
`9319326`):

- `kurena/drt-displacer-ripup` — the §2.4 escalation follow-up
  `drt-res-hist` already named; touches `bad`-construction /
  rip-up logic in `route_prepared`, disjoint from the res-hist
  read side but same file.
- `kurena/drt-wave-steer`, `kurena/drt-attach-refusal-census` —
  same-file risk, unknown scope until their implementations land.
- `kurena/cts-pin-balance`, `kurena/n7-power-gap`,
  `kurena/e7-*`, `kurena/perf-drt-jpeg`, `kurena/sta-*` —
  different stages/files; clean takes expected.

Conflict shape if any: this ticket's `maze.rs` delta is
additive and localized — `ResStats`/`ResTotals` types beside
`ScanStats`, a `stats` field on `ResHist`, counter bumps at
existing call sites, optionally `NetRun.cost_cache` + memo
check in `extend_once`, optionally consts near line 44–52. The
res-hist block (~800–960) and `route_prepared` tail (~5260–5520)
are the hot regions; sibling drt work concentrates in the same
two regions, so textual conflicts are plausible but semantic
conflicts unlikely — counters and caches compose with rip-up /
steer logic by construction (they observe, they do not steer).

Resolution rule: keep both feature sets; counters observe
whatever the merged mechanism does; never gate a counter behind
the other feature's flag.

## Final merge to dev (via `kurena approve`)

- **Version**: `[workspace.package] version` patch bump rides
  the first functional commit (instrumentation counts — it adds
  unconditional counting). If the card flips the default, that
  commit bumps again only if it lands separately; prefer folding
  the flip into the last functional commit so one bump covers
  the ticket.
- **Goldens**: untouched unless the default flips. Step-0
  byte-identity is a gate condition, so `*.routed.def` /
  `*.reference.json` diffs must be empty on this branch; if the
  flip is approved, regenerate via `generate_drt_ours.sh` /
  `check_drt_ours.sh` as written — never hand-edit.
- **Cargo.lock / Cargo.toml deps**: no new dependencies planned
  (HashMap/BTreeSet/atomics all std) — `Cargo.lock` should not
  move; if it does, it's a red flag to investigate, not resolve
  blindly.
- **docs/results.md**: appends only — sibling entries land
  chronologically; keep both.
- **`docs/status.md` "Last updated"**: chain convention — this
  ticket's line becomes head, prior line demotes to `Previous:`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (conflict surface)
- `Cargo.toml`, `Cargo.lock`
- `docs/results.md`, `docs/status.md`, `docs/e6-*.md`
- `tests/designs/gcd/`, `tests/designs/picorv32/` (goldens —
  only on an approved default flip)
- `kurena/tasks/drt-res-hist-read-cost/`
