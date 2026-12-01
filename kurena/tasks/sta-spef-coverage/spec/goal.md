# sta-spef-coverage: parse-coverage audit over committed SPEFs

The SPEF reader (`readers/spef.rs`) implements units conversion,
`*D_NET` ground caps + resistors, coupling caps with the
half-to-owner convention, and name unescaping (bus brackets,
hierarchy). E3 SPEF gates pass on gcd/picorv32/aes/ibex — but
coverage was proven on *those* files only. Committed SPEFs now
include much larger and structurally different files:
`jpeg.routed.spef` (36 MB), `ibex.routed.spef` (10 MB),
`picorv32.rcx.spef` / `*.guide.spef` (OpenRCX output — bus
names, hierarchy, unit variants), `repro_extreme_ceff/top.spef`.
An external review asks whether OpenRCX-produced SPEF constructs
actually parse — this is a conditional ("if unverified, test
it"), so step 1 is the audit.

## Scope

1. **Construct census.** Enumerate what the committed SPEFs
   actually contain: `*SCALE`/unit lines and their unit tokens,
   `*D_NET` feature usage (`*CAP`/`*RES`/`*I`/`*CONN`/`*FREQ`/
   `*END` variants present), coupling-cap (`*I` second-node)
   frequency, name-escape patterns (bus `\[`, hierarchy `.`/`/`,
   escaped chars), net-count distribution. Table in
   `docs/results.md`.
2. **Parse smoke test.** A test (or committed script) that runs
   the SPEF reader over EVERY committed `.spef` under
   `tests/designs/` — parse-only is fine for the 36 MB jpeg
   file (STA accuracy on jpeg SPEF is a separate known
   residual); record per-file parse result + timing. Any file
   that fails to parse is a bug — fix the reader, do not skip
   the file.
3. **Coupling-cap verification on real SPEF.** The
   half-to-owner convention is implemented; verify it fires
   correctly on a real hierarchical/bus-notation SPEF
   (`picorv32.rcx.spef` or `*.guide.spef`): coupling caps land
   on the owner net's nodes, values in-range, and a spot-check
   net's total cap matches a hand computation or OpenSTA's
   view of the same file.
4. **Fix what the audit finds.** Unit tokens the reader
   rejects, `*D_NET` variants it doesn't handle, name unescape
   gaps — fix in `readers/spef.rs` with unit pins per construct.
   Anything genuinely out of scope (e.g., SPEF features no
   consumer needs) is named, not silently dropped.

## Hard constraints

- Reader changes must not alter results on already-passing
  SPEFs — gcd/picorv32/aes/ibex SPEF gates stay green with
  identical values (parse output for existing files
  byte-comparable where feasible).
- No synthetic SPEF claims: every "handles X" statement cites
  a committed file that contains X.
- Determinism unaffected (reader is single-threaded parse).

## Files

- `crates/grus-eda-core/src/readers/spef.rs`
- `crates/grus-eda-core/tests/` (parse smoke + construct pins)
- `docs/results.md` dated entry (construct census + per-file
  parse table)
