# docs — repository doc updates

All doc text in English. Numbers transcribed from
`design/run-record.md` / `runs/drt-antenna-attrib/`
artifacts — never hand-rounded (AGENTS: reference numbers come
from emitted files).

## `docs/results.md` — new dated entry (append at end)

Match the existing entry shape (see the 2026-12-09
e7-antenna-refresh entry). Required content:

- date, design (`picorv32`), ticket (`drt-antenna-attrib`);
- headline: ours DEF 119 net / 236 pin vs OpenROAD routed DEF
  19 / 19 (`check_antennas`, pinned `librelane:3.0.16`);
- decomposition shares: T1 layer-group × partial/cumulative
  shares for both DEFs, T8 class counts (the gate numbers),
  T2 severity headline (top-10 share — thin-margin vs
  extreme-wire answer), T7 diode census verdict;
- per-net join status: `drc::antenna` still exact vs
  `check_antennas` (Phase A re-verifies on both DEFs via the
  drc-JSON cross-check; Phase B re-verifies on the regenerated
  DEF);
- runtimes: probe legs (container wall + `runtime_ms.antenna`),
  decompose runs, emit `route_ms` only if fallback fired,
  Phase B emit if it ran;
- verdict line: `mechanism-named:<class> <net share>` or
  `diffuse` + the sharpened residual statement + the four
  hypothesis verdict lines (decision.md §2);
- Phase B outcome or the explicit measurement-only note;
- version decision (bump iff functional change shipped).

## `docs/e7-drc.md` §20 — "Gate posture and residuals"

Extend the existing antenna paragraph (the one recording
119/236 + exact join + "surplus is routed-wire exposure,
named not fixed") with the attribution outcome:

- mechanism-named: "attributed to `<class>` — N/119 violating
  nets (drt-antenna-attrib, docs/results.md <date>)";
- diffuse: replace/extend "named not fixed" with the
  decomposition summary — e.g. dominant layer/rule-kind
  histogram and the residual's sharpest form;
- keep the 119/119 exact-join and unrouted-zero-overlap facts
  verbatim — they remain true;
- if Phase B shipped: update counts to the post-fix numbers
  and name the fix + prove-red record; the "named not fixed"
  clause is then removed, not left stale.

## `docs/status.md`

- **Last-updated prepend** at the top entry (the long
  `Last updated: <date> (...)` line — prepend a new dated
  clause per convention, keep prior text).
- **E7 row** (the big stage table, ~line 40): append a tail
  clause to the row's last cell — antenna attribution outcome
  + ticket name + results.md date pointer.
- **Numbered item 4** (~line 49, the E7 DRC residual item):
  extend the antenna clause with the attribution outcome —
  same content as the §20 update, one sentence.

## `kurena/tasks/drt-antenna-attrib/design/` (committed artifacts)

- `run-record.md` — commands run, wall times, sha256s, the
  T1–T8 table transcription, verdict + hypothesis lines,
  Phase-B decision, deviations (created during implementation);
- `decision.md`, `decomposition.md`, `measurement.md`,
  `probes.md`, `phase-b.md`, `steps.md`, `docs.md`,
  `overview.md` — this design set, committed with the ticket.

## Not touched

- `picorv32.drt.ours.reference.json` / any committed golden —
  Phase A measurement-only; Phase B regenerates via
  `check_drt_ours.sh` as part of the fix commit.
- `Cargo.toml` version — Phase A no bump; Phase B bump rides
  the functional commit.
- `crates/` — Phase A forbidden; Phase B only per
  phase-b.md.
