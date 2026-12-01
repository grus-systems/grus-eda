# Construct census — method and table schema

Acceptance leg 1: "Construct census table in `docs/results.md`: units,
`*D_NET` features, coupling caps, name escapes across all committed
SPEFs (jpeg/ibex/picorv32 rcx+guide included)."

## Method

Two complementary passes, both run during implementation and recorded
in the `docs/results.md` entry:

1. **Text pass** (committed script or documented one-liner set — pick
   whichever is shorter; the commands go in the results entry per E0
   lesson 9): per file, count section keywords, unit lines, `*D_NET`/
   `*CAP`/`*RES`/`*END` arity, `*NAME_MAP` entries, escape sequences
   (`grep -o '\\.' | sort | uniq -c`), CRLF, and value sanity
   (non-numeric/negative totals). This sees constructs *before* the
   reader's subset filter — it is the honest "what the files contain"
   table.
2. **Parse pass**: the smoke test's per-file output (nets, caps,
   resistors, wall ms) — see `tests.md`. The caps-vs-`*CAP`-lines
   delta is the coupling+half accounting check (e.g. picorv32.rcx:
   41,603 ground + 155,122 coupling-first + 155,122 halves =
   351,847 stored cap entries).

The census table in `results.md` gets one row per `.spef` found under
`tests/designs/` (17 at planning time — the set is whatever the
worktree/CI artifact provides; the entry names the count and lists
rows, marking which are git-tracked vs generated).

Collision check: `spef.nets.len()` vs the `*D_NET` count per file —
`HashMap::insert` silently overwrites, so `nets < dnet_count` means an
unescape/NAME_MAP collision dropped a net (planning probe: 0 on all
17; keep the comparison in the table so a future file can't hide one).

## Columns (fixed schema)

| column | source |
|---|---|
| file | path relative to `tests/designs/` |
| tracked? | `git ls-files --error-unmatch` yes/no |
| bytes | `stat` |
| units | the `*T_UNIT`/`*C_UNIT`/`*R_UNIT`/`*L_UNIT` value+unit tokens |
| `*NAME_MAP` | entry count or `—` |
| `*D_NET` | count (always 3 fields — assert, don't just count) |
| `*CAP` ground / coupling | NF==3 / NF==4 counts under `*CAP` sections |
| `*RES` | count (NF==4) |
| `*CONN` | `*I`/`*P` counts (informational — ignored by reader) |
| escapes | `\[ \] \. \$` counts (others if any appear) |
| hierarchy | `/`-bearing names count (0 everywhere at planning time) |
| other sections | `*FREQ`, `*SCALE_*`, etc. present? (none at planning time) |
| parse | `Ok`/`FAIL <error>` + ms + nets/caps/res counts |

## Known-answer checks the census must reproduce

Planning-probe values (release `load_spef`, M4 worktree) — the
implementation's table should land within noise on ms and exactly on
counts; any count divergence is a finding, not noise:

| file | nets | caps | res | ms |
|---|---|---|---|---|
| aes.routed.spef | 9,038 | 44,035 | 106,596 | 31.5 |
| gcd.guide.ours.spef | 269 | 3,281 | 3,223 | 1.2 |
| gcd.guide.spef | 269 | 2,151 | 2,884 | 1.0 |
| gcd.rcx.spef | 269 | 8,394 | 1,037 | 1.6 |
| gcd.routed.spef | 268 | 1,078 | 2,685 | 0.9 |
| gcd/runs/n4/gcd_pd.spef | 269 | 1,128 | 859 | 0.5 |
| gcd/runs/n4/gcd_pd_nobrack.spef | 269 | 1,128 | 859 | 0.6 |
| gcd/runs/n4/gcd_pd_v2.spef | 269 | 1,128 | 859 | 0.6 |
| ibex.routed.spef | 12,127 | 58,058 | 141,702 | 33.3 |
| ibex/runs/ibex_pd.spef | 12,129 | 60,683 | 48,554 | 18.4 |
| jpeg.routed.spef | 46,567 | 197,743 | 485,178 | 122.1 |
| picorv32.guide.ours.spef | 6,744 | 116,616 | 115,896 | 31.2 |
| picorv32.guide.spef | 6,744 | 68,818 | 90,255 | 22.5 |
| picorv32.rcx.spef | 6,744 | 351,847 | 34,859 | 57.0 |
| picorv32.routed.spef | 6,743 | 30,805 | 75,708 | 18.0 |
| repro_extreme_ceff/top.spef | 1 | 2 | 1 | ~0 |
| sta_edge/resistor_loop/edge.spef | 1 | 6 | 7 | ~0 |

(Counts are reader-output `caps`/`resistors` vec lengths — caps
include coupling halves; res includes self-loops the tree later
drops. ms is a single warm run; record methodology in the entry.)

## Escape-pattern detail to record

- `picorv32.rcx.spef` NAME_MAP values carry `\[`,`\]` (2,445 pairs)
  and `gcd.rcx.spef` additionally `\.` (36) and `\$` (32) — the only
  file exercising `\.` unescape.
- `jpeg.routed.spef` mixes bare `amp[0]` and escaped
  `dc_diff_dout\[0\]` `*D_NET` names in the same file — unescape must
  be a no-op on the bare form (it is: `Cow::Borrowed` path).
- `gcd.guide.ours.spef` (our writer) emits `\$` but bare `[` `]`;
  `picorv32.guide.ours.spef` emits no escapes at all — writer
  inconsistency is *not* this task's scope; census notes it.
