# drt-neg-wave-residual — Docs

## `docs/results.md` — appended entry (chronological, end of file)

Dated entry carrying the acceptance's core deliverable — the
mechanism named with numbers:

- **Phase-A record**: `wave_pins`/`blocker_ext` shapes, where
  they hook, observational-only argument.
- **Owner window outcomes**: moved / recommitted /
  failed-to-reroute counts (overall + `commit_iter` spread +
  pin-weighted via surviving-wall joins).
- **Surviving-wall classes**: `ExtMoved / ExtRecommitted /
  WindowNew / WindowRecommit / Standing` counts, overall and
  restricted to paired-`neg_wave`-evidence owners.
- **Unpaired-gap decomposition**: 637 nets → `nopath0` /
  `all_unattributed` / `partial`; per-pin `wave_pins` bucket
  totals × probe cause (the 1,406-pin `neg_wave` breakdown by
  `AttachUnseen`/`NoFrontierArc`/`FrontierClean`/
  `BlockedNoHit`/`Attributed`).
- **Migration crosstab**: `neg_attach_stub` (626) offer-class
  distribution vs owner-moved status.
- **Decision**: branch taken (B1/B2/B3/B4) + the gate numbers
  that selected it.
- **Before/after tables**: unrouted nets/pins, `neg_wave` /
  `neg_attach_stub` / `neg_wave_obs_frontier` /
  `neg_wave_unattributed` / geom class recounts, WB|/WX|/WE|
  census lines, route_digest/DEF xxh3, DRC/antenna — all four
  postures.
- Prove-red record, what was run vs not (name every leg +
  duration class; picorv32 s4 ~20–35 min attended).

## `docs/e6-drt.md`

- §7 probe/root-cause description (~1051–1140): the unrouted
  taxonomy gains `wave_pins` (per-`NoPath`-pin postmortem
  detail + bucket meanings) and `blocker_ext` (extension-
  window owner outcomes + surviving-wall classes); the
  pairing rule paragraph notes `wave_pins` covers the
  unpaired case the `blockers` vec cannot.
- The `AttachCensus.blockers`/extension paragraph (~786–874):
  the window now has an outcome census — fired_iter, per-
  owner moved/recommit/failed, surviving-wall classes; if B1
  ships, "one-shot" → "bounded windows (≤2)".
- Constants table (~633): `ATTACH_EXT_SOFT_ITERS` row gains
  the window bound if B1 ships.

## `docs/e6-negotiation.md`

- §2.4 rip-up / bad-set section (~295–340): the extension's
  measured outcome — whether re-queued blocker owners moved
  or recommitted; if B1 ships, the iterated-window mechanism
  and its bound; if B2, the ordering rule; if B4, the named
  residual with its evidence pointer to results.md.

## `docs/status.md`

- Header "Last updated" line per convention.
- E6 row: residual figures post-measurement — picorv32 s4
  unrouted nets/pins, `neg_wave`/`neg_attach_stub` pin
  counts, unpaired-net count, and the named mechanism (or
  "named residual: <mechanism>" if B4).

## Committed extracts (`.log` convention)

Per prior tickets — trim to legs actually re-run, include the
new census sections (`WX|`/`WE|` or whatever the implement
names them):

- `tests/designs/gcd/gcd.drt.neg-wave-residual.s4.log`
- `tests/designs/gcd/gcd.drt.neg-wave-residual.default.log`
- `tests/designs/picorv32/picorv32.drt.neg-wave-residual.s4.log`
- `tests/designs/picorv32/picorv32.drt.neg-wave-residual.default-steer.log`

(If B4/Phase-A-only: the Step-4 measurement legs' extracts —
same filenames; the `.pre.log` baseline extracts stay
uncommitted scratch in `runs/` unless a prior convention
commits them — check `tests/designs/*/README` and the
v0.18.10 extracts' precedent before deciding.)

## Version

`Cargo.toml` `[workspace.package] version` 0.18.10 →
**0.18.11** (patch — observational census surface + possible
bounded quality fix) in the last code commit per AGENTS §5 —
the Phase-B commit if a fix ships, else the Phase-A/docs
commit. Same commit as the functional change, never separate.
