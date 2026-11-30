# Conditional reader fixes — decision rules

Every committed SPEF parses today (planning probe, all 17 files), so
this task is *expected* to land tests + census + docs with **no reader
change**. The fixes below are the candidate set; each triggers only if
the census/invariant sweep surfaces it in a committed file, or if the
audit judges it a silent-correctness bug worth a pin. Anything not
triggered is named in `docs/results.md` as a residual, not silently
dropped (spec: "named, not silently dropped").

## F1 — `*D_NET` overwrite without `*END` (planned, cheap)

`parse_spef`'s `*D_NET` arm does `current = Some(...)`
unconditionally: a second `*D_NET` before `*END` silently discards the
first net (it never reaches `ended`). The EOF case already bails
("`*D_NET` without `*END`"); the mid-file case is the same defect one
line earlier. No committed file triggers it — malformed-input
hardening, not coverage.

- **Fix**: in the `*D_NET` arm, `if current.is_some() { bail!("SPEF
  line N: *D_NET without *END") }` before assigning.
- **Pin**: unit test — `*D_NET A 1 … *D_NET B 1 … *END` errors.
- **Cost/risk**: 3 lines + 1 test; cannot change output on any file
  that currently parses (a file hitting this path today loses data
  silently — no valid SPEF does this).
- **Decision**: land it. It is the only candidate that is a genuine
  silent-data-loss path; everything else below is named-only.

## F2 — dangling `*N` NAME_MAP reference falls back to literal (named residual)

`resolve()` on `*999` with no `*999` map entry returns the literal
`*999` as a name — a `*D_NET *999` becomes a net literally named
`*999`, and `*CAP`/` *RES` nodes likewise dangle. No committed file
has a miss (census: every `*N` token resolves). Bailing would be
speculative strictness — OpenSTA's behavior on dangling refs is
unverified, and `*`-leading literals are technically possible in
hand-written SPEFs (`repro_extreme_ceff`, `edge.spef` authors control
their names). **Name in results.md; do not change.**

## F3 — `unescape_spef_name` strips every `\` (named residual)

`name.replace('\\', "")` maps `\\` → `` and `\x` → `x` for any `x`.
IEEE 1481 escaping is per-character, so a literal backslash would
need `\\` → `\`; no committed file contains `\\` (census escape
histogram: only `\[`,`\]`,`\.`,`\$`). Changing it risks altering
names on files we haven't seen; the strip-all rule is correct for
every escape the corpus produces. **Name in results.md; do not
change.**

## F4 — unit/section lines accept trailing tokens (named residual)

`*C_UNIT 1 PF EXTRA` parses (only `tokens[1..2]` read); `*CAP`/` *RES`
index fields aren't validated as integers; `*L_UNIT`, `*FREQ`,
`*SCALE_*` lines are skipped by the section-`None` path. All benign
on the corpus — `*L_UNIT` has no consumer by design, and the others
don't occur. **Name in census "other" column; do not change.**

## F5 — `*NAME_MAP` value is unescaped at insert, `*N:suffix` suffix is not (verified OK)

`resolve("*12:3")` → `format!("{name}:{s}")` — `name` is already
unescaped, `s` is raw. Suffixes in the corpus are `:NNN`/`:PIN` — no
escapes possible. Verified consistent; **no change, note in census**.

## F6 — anything the census finds that IS in a committed file

If the text pass surfaces a construct the reader rejects or mangles
(e.g. a new unit token, a `*D_NET` arity, an escape form), that is a
real bug: fix in `spef.rs` + unit pin per `tests.md` §3, prove the
pin red pre-fix (AGENTS §7 lesson 7), and re-run the gate SPEFs.
None are known at planning time — this clause exists so the design
covers the contingency the spec explicitly allows.
