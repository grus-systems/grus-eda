# docs — posture and record updates

Doc changes for `drt-wave-steer-default`. All text English; posture
claims cite measured evidence only (`measurement.md` §7 table).

## `docs/status.md`

- **Last-updated line** (prepend, matching convention): new dated
  entry — `drt-wave-steer-default` flips `wave_steer` to default-on
  (bounded `RelativeMin`); `--no-wave-steer` reproduces the pre-flip
  OFF route byte-identically (digest pins `0xb5e6912dae8f0634` gcd /
  `0x1fd7693db8b786c4` picorv32 hold under the opt-out);
  `OccMode::Disabled` unaffected. Evidence pointers: CS/CO
  same-session `route_ms` 1.092× ≤ 1.5×, steered census benefit
  retained (picorv32 4,930/1,814 vs OFF 4,607/2,137), jpeg JS/JO
  `--max-iters 2` `route_ms` 1.103× / unrouted −7.7 % — with the
  `--max-iters 2` limitation named inline.
- **E6 table row** (~L63): the parenthetical "§3.4 wave steering
  landed opt-in … `wave_steer` default-on is eligible pending the
  merge-commit posture line" → "§3.4 wave steering **default-on**
  (bounded `RelativeMin`; `--no-wave-steer` opt-out reproduces the
  pre-flip OFF route)". Keep the census/digest figures; update
  "opt-in" wording wherever it describes shipped state.

## `docs/e6-drt.md`

- **Steering paragraph** (~L579–597): "opt-in — `--wave-steer`" →
  default-on description: `MazeConfig::default().wave_steer ==
  true`, `RelativeMin` surcharge; `--no-wave-steer` is the OFF
  reproduction; `--wave-steer` remains as the explicit-on override.
  Update the "never builds the table (byte-identical)" sentence to
  name both OFF paths (`wave_steer=false`, `OccMode::Disabled`).
- **Surcharge paragraph** (~L599–615): "opt-in" → shipped steered
  mode; `absolute` remains the unbounded reproduction escape.
- **Cost table** (~L627): the `ATTACH_BLOCK_PRICE`/steering rows —
  update "(`wave_steer` only)" phrasing to reflect default-on and
  the opt-out.
- **Closure-cost note** (~L889–891): "default-on is eligible" →
  "default-on shipped (`drt-wave-steer-default`)" with the digest/
  census pointers.
- Any other "opt-in"/"pending measurement card" phrasing tied to
  `wave_steer` posture — grep `opt-in`/`wave_steer`/`wave-steer` in
  the file and update each site that describes *shipped* behavior
  (historical measurement narrative stays as recorded history).

## `docs/e6-negotiation.md`

- **Header status paragraph**: the "shipped **opt-in**
  (`--wave-steer`)" clause and the bounded-variant paragraph —
  update to record default-on (`drt-wave-steer-default`): shipped
  steered mode is `RelativeMin` and is the default; opt-out
  `--no-wave-steer`.
- **§3.4** (~L490–569): outcome text — "implemented, opt-in" →
  default-on with the evidence chain (bounded route-identity →
  closure-cost fix → CS/CO 1.092× → flip). Keep the mechanism
  description; update posture sentences only.

## `docs/results.md`

Append a dated entry (match existing entry style — design, legs,
numbers, runtime, honest caveats):

- The flip itself: `MazeConfig::default().wave_steer` → `true`,
  `--no-wave-steer` opt-out, `0.18.0`.
- M1 gcd default-path: digest `0x9e55ce1b47630d34`, 199/70,
  probe crosstab (70 nets / 84 pins; classes 40/40/4).
- M2 opt-out byte-identity: `cmp` result vs pre-flip
  `gcd.drt.ours.routed.def` (sha recorded).
- M3 golden regen: steered `gcd.drt.ours.*` artifacts + self-DRC /
  Magic gate outcome.
- M4/M5 if run: picorv32 steered census/probe + golden state;
  if skipped, name the pre-flip picorv32 golden explicitly.
- The evidence it rests on, cited not re-measured: CS/CO 1.092×,
  census deltas, JS/JO jpeg `--max-iters 2` numbers — **with the
  `--max-iters 2` limitation named** (early-iteration picture, not
  the full 8-iteration route).

## `kurena/tasks/drt-wave-steer-default/design/`

These docs — committed per kurena convention (pipeline artifacts
stay committed). `decision.md` receives the posture record.

## Explicit non-updates

- `docs/e6-negotiation.md` rev-history / review narrative —
  historical record, not shipped-state description.
- `docs/results.md` prior entries — append only.
- `README.md` — no stage-gate language references `wave_steer`
  posture (verified: no hits needed beyond the above).

## Files

- `docs/status.md`
- `docs/e6-drt.md`
- `docs/e6-negotiation.md`
- `docs/results.md`
- `kurena/tasks/drt-wave-steer-default/design/` — this file set
