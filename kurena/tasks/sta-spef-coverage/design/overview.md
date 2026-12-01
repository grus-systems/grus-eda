# sta-spef-coverage — overview

Spec of record: `kurena/tasks/sta-spef-coverage/spec/{goal,acceptance}.md`.
Parse-coverage audit of `readers/spef.rs` over every SPEF under
`tests/designs/`, motivated by an external review asking whether
OpenRCX-produced SPEF constructs actually parse.

## Planning-probe findings (2026-11-30, this worktree)

A scratch binary (`load_spef` over every `*.spef` found under
`tests/designs/`, release build) parsed **all 17 files successfully**.
The audit is therefore expected to be census + regression-pin + docs
work, with reader fixes only if the census surfaces a construct the
reader mishandles *silently* (every file already parses — a parse
failure would have shown up in the probe).

### Committed vs generated inputs

Only **6** `.spef` files are git-tracked:

- `tests/designs/gcd/gcd.guide.ours.spef`
- `tests/designs/gcd/gcd.guide.spef`
- `tests/designs/gcd/gcd.rcx.spef`
- `tests/designs/gcd/gcd.routed.spef`
- `tests/designs/repro_extreme_ceff/top.spef`
- `tests/designs/sta_edge/resistor_loop/edge.spef`

The other 11 on disk are gitignored generated artifacts
(`.gitignore` "over 1 MB" / `runs/` rules): `aes.routed.spef`,
`ibex.routed.spef`, `ibex/runs/ibex_pd.spef`,
`jpeg.routed.spef` (36 MB), `picorv32.{routed,rcx,guide,guide.ours}.spef`,
`gcd/runs/n4/gcd_pd{,_nobrack,_v2}.spef`. They reach test worktrees via
`worktree_seed = ["tests/designs/"]` (`workflow.toml`) and CI via the
`reference-inputs` artifact — **except `*/runs/*`**, which CI never
uploads. The smoke test must therefore *discover* `*.spef` at runtime
and hard-require only the 6 tracked paths; requiring generated files
would break CI (`runs/` SPEFs are absent there) and a bare checkout.

### Construct census (raw counts, regenerate authoritatively)

| construct | finding |
|---|---|
| `*T_UNIT` | `1 NS` in all 17 files |
| `*C_UNIT` | `1 PF` in all 17 |
| `*R_UNIT` | `1 KOHM` ×14, `1 OHM` ×3 (`gcd.rcx`, `picorv32.rcx`, `edge.spef`) |
| `*L_UNIT` | `1 HENRY` ×17 — parsed line, value unused (no inductance consumer) |
| `*NAME_MAP` | only `*.rcx.spef`: gcd 653 entries, picorv32 17,016 |
| `*D_NET` | always 3 fields; name is `*N` map ref (rcx) or literal (others); 0 collisions after unescape |
| `*CAP` | 3-field ground caps everywhere; **4-field coupling caps only in `*.rcx.spef`**: gcd 3,544, picorv32 155,122 |
| `*RES` | always 4 fields |
| `*CONN` | `*I`/` *P` entries corpus-wide (403,201 / 2,689; 5 and 3 fields) — ignored by design (`PIN_CAP NONE`) |
| `*FREQ`, `*SCALE_*` | absent in all 17 |
| hierarchy `/` | `*DIVIDER /` declared everywhere; **no hierarchical names** (flat designs) |
| escapes | `\[`,`\]` widespread; `\$` in the gcd-family files (`guide.ours`/`guide`/`rcx`/`routed`/`runs/n4/gcd_pd*`); `\.` only in `gcd.rcx` NAME_MAP (36×); mixed escaped (`dc_diff_dout\[0\]`) and bare (`amp[0]`) bus brackets coexist in `jpeg.routed.spef` |
| values | all finite non-negative floats; sci notation present (`1e-06`, `5.06285e-06`); zero caps present |
| line endings | no CRLF; ASCII whitespace only |

### Coupling-cap semantics on real files (verified by probe)

`picorv32.rcx.spef` `*D_NET *3` (clk) line 3181:
`3181 *15308:CLK *1979:285 0.000259718` (`*15308`→`_09914_`,
`*1979`→`_01567_`):

- clk's `caps` contains `("_09914_:CLK", 0.000259718)` — full value on
  the first node in the listing net; clk's caps contain **no**
  `_01567_:285` entry.
- `_01567_`'s `caps` contains `("_01567_:285", 0.000129859)` — exactly
  half, in the second node's owner net.

RCX writes each coupling under **both** nets' `*D_NET` blocks with the
same orientation. Consequences, all observed and correct under the
implemented model:

- The victim node accumulates `v/2 + v/2 = v` across the two listings
  (e.g. `alu_out[0]`'s `_09947_:D` holds halves
  `5.04435e-06`, `4.45117e-05`, `1.55512e-04` twice each).
- The victim net's `SpefNet` also carries the coupling's *first-node*
  full value under the foreign aggressor's node name
  (`alu_out[0]` caps include `clk:14782`, `clk:14793`, `clk:18471`) —
  dead-island nodes (no resistors), absorbed by the existing
  dead-component path in `spef_net_tree`.
- Probe totals: picorv32.rcx 155,122/155,122 coupling halves placed
  (79,757 cross-net), gcd.rcx 3,544/3,544 (1,851 cross-net), zero
  unowned second nodes.

This double-listing is why the "half-to-owner" rule exists; the test
must assert the *observed* convention, not a single-listing ideal.

## Scope → files

- `crates/grus-eda-core/src/readers/spef.rs` — conditional reader fixes
  + construct unit pins (only if `fixes.md` criteria trigger).
- `crates/grus-eda-core/tests/spef.rs` — new integration test: parse
  smoke over discovered `.spef` files + real-file coupling verification.
- `docs/results.md` — dated entry: construct census table + per-file
  parse result/timing table + coupling spot-check numbers.
- `docs/e3-sta.md` — SPEF-reader section touch-up only if reader
  behavior changes (AGENTS §7 lesson 8).
- `Cargo.toml` — `[workspace.package] version` patch bump **iff**
  `src/` changes land.

## Non-goals

- STA accuracy on `jpeg.routed.spef` — named residual (OpenSTA #582
  out-of-table extrapolation), parse-only coverage here.
- `*FREQ`/`*SCALE_*`/inductance support — absent from every committed
  SPEF; named in the census as out of scope, not implemented.
- `spef_parasitics`/`NetRcTree` changes — the audit covers the reader;
  downstream semantics are already gated by existing STA tests.
