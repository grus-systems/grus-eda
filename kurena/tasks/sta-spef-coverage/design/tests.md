# Tests — smoke coverage, coupling verification, construct pins

Three test surfaces. Integration tests live in the new
`crates/grus-eda-core/tests/spef.rs` (public API only:
`grus_eda_core::readers::{load_spef, parse_spef}`); construct unit pins
that exercise `parse_spef` on inline strings stay in
`src/readers/spef.rs`'s existing `#[cfg(test)]` module next to
`SAMPLE`-based tests. Real-file assertions that need committed inputs
can live in either — prefer `tests/spef.rs` for anything keyed to
`tests/designs/` paths so `spef.rs` stays unit-pure.

`test_support` is a private module (`mod test_support;` in `lib.rs`)
— integration tests replicate the two helpers locally, same as
`tests/drt.rs`/`tests/drc.rs` do:

```rust
fn designs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs")
}
fn require(path: &Path) -> PathBuf { /* panic naming the path if absent */ }
```

## 1. Parse smoke — `test_every_spef_under_tests_designs_parses`

- Hard-require the **6 git-tracked** SPEFs (they must exist on every
  checkout): `gcd/{gcd.guide.ours,gcd.guide,gcd.rcx,gcd.routed}.spef`,
  `repro_extreme_ceff/top.spef`,
  `sta_edge/resistor_loop/edge.spef`.
- Recursively discover every other `*.spef` under `tests/designs/`
  (covers the gitignored generated files when seeded/CI-artifact'd;
  absent on bare checkout and for `*/runs/*` on CI — discovery, not a
  list, is what keeps this honest in all three environments).
- For each discovered file: `load_spef`, record `(path, Ok/Err,
  elapsed ms, nets, caps, res)`; `assert!(result.is_ok())` per file —
  a failure is a bug to fix in the reader, never a skip (spec).
- Assert `discovered.len() >= 6` and that the 6 tracked paths are all
  in the discovered set (guards against a discovery regression
  silently shrinking coverage).
- `println!` the per-file table (visible under `--nocapture`); the
  authoritative table lands in `docs/results.md` (`census.md`).
- Timing note (AGENTS §7 lesson 10 / honest measurement): single
  `Instant` per file, warm page cache after the first file; label it
  "warm parse" in results.md. No cold-path claims.

Dev-profile cost: jpeg alone measured 122 ms in release; the whole
set is sub-second warm. The verify profile is release-speed, so this
test is cheap. Do **not** `#[ignore]` it.

## 2. Coupling half-to-owner on real SPEFs

Acceptance: "verified on a real hierarchical/bus SPEF with a
spot-check number." `picorv32.rcx.spef` is the target (155,122
couplings, bus names, NAME_MAP); `gcd.rcx.spef` is the small
cross-check (3,544).

### 2a. Pinned spot-check (deterministic, regeneration-fragile — say so)

Parse `picorv32.rcx.spef`, assert on `spef.nets`:

- `nets["clk"].caps` contains `("_09914_:CLK", 0.000259718)` — the
  full value of `*CAP 3181 *15308:CLK *1979:285 0.000259718` under
  `*D_NET *3`.
- `nets["clk"].caps` contains **no** entry named `_01567_:285`.
- `nets["_01567_"].caps` contains `("_01567_:285", 0.000129859)` —
  exactly half (`0.000259718 / 2`, division by 2 is exact in f32;
  compare with a small epsilon `1e-12` since the file literal and
  the test literal parse through the same `fast_float2` path —
  actually the test should write the literal as `f32` and halve, or
  compare `abs diff <= 1e-9`; pick whichever survives clippy).
- `nets["alu_out[0]"]` (bus name through NAME_MAP + `\[0\]` unescape)
  caps contain `("clk:14782", 1.00887e-05)` — full value on the
  foreign first node inside the victim net's dead-island set — and
  two `("_09947_:D", 5.04435e-06)` entries (the same coupling listed
  under both nets' blocks lands half in each listing).

These pins cite line numbers in comments (`picorv32.rcx.spef:3181`,
`:250760`) per the "every handles-X cites a committed file" rule —
note in the comment that the file is a generated artifact and a
regeneration may legitimately move the numbers (then the pin is
re-pinned from the new file, same as `parses_the_gcd_routed_rcx_spef`'s
`nets.len()==269` precedent).

### 2b. Invariant sweep (regeneration-robust)

Text-scan the same file for 4-field `*CAP` lines and, with a local
NAME_MAP replica (~40 lines, same `*N[:suffix]` + strip-`\` rules —
this duplicates `resolve` deliberately so the test checks the reader
against an independent implementation, not against itself):

- sample cap: every coupling, or first ~2,000 for runtime — 155k
  iterations of HashMap lookups is fine even in verify profile
  (probe did all 155k in 0.56 s release incl. full parse);
- for each `(dnet, first, second, v)`: assert `nets[dnet].caps`
  contains `(first_resolved, v)` — full value on first node in the
  listing net;
- assert `nets[dnet].caps` does **not** contain `(second_resolved,
  v/2)` unless `second`'s owner *is* `dnet` (skip this negative arm —
  owner computation is the reader's private business; instead assert
  the positive form below);
- assert **some** net's caps contains `(second_resolved, v/2)` —
  the half always lands (probe: 0 unowned across both rcx files);
- assert at least one sampled coupling resolved cross-net (probe:
  ~51% do — e.g. clk→`_01567_`), proving the owner mechanism is
  exercised, not vacuously same-net.

Same sweep on `gcd.rcx.spef` (3,544 couplings — run it exhaustively).

If the invariant sweep proves flaky on value-equality (two distinct
caps coincidentally equal to `v/2` on the same node name — possible
but the node-name+value pair makes it rare), weaken to "contains a
cap entry on `second_resolved` within `1e-6` relative" and record
the weakening in results.md.

## 3. Construct pins (per construct in committed files)

Census-driven; each pin names the file that contains the construct
(no synthetic-only claims). Candidates — finalize against the census
table; skip any the census shows absent:

- `*R_UNIT 1 OHM` path: `gcd.rcx.spef` parses with `r_scale=1e-3`
  (already implicit via `parses_the_gcd_routed_rcx_spef`; add an
  explicit resistor-value assertion if cheap — e.g. a known
  `("clk","clk:7")` resistor ≈ `5.51247e-3` kohm).
- NAME_MAP `*N:suffix` resolution + `\.`/`\$`/`\[\]` unescape:
  `gcd.rcx.spef` `nets` contains `dpath.a_lt_b$in0[0]` and
  `ctrl.state.out[1]` (raw map values `dpath\.a_lt_b\$in0\[0\]`,
  `ctrl\.state\.out\[1\]`).
- Bus brackets: `jpeg.routed.spef` `nets` contains both `amp[0]`
  (bare brackets) and `dc_diff_dout[0]` (escaped source) — proves
  both spellings converge.
- `*P`/` *I` CONN variants ignored: `repro_extreme_ceff/top.spef`
  has `*I u1:Y O *D sky130_fd_sc_hd__nor2_2` + `*P y O` and parses
  to exactly 1 net / 2 caps / 1 resistor — pin those counts.
- `edge.spef` (hand-written fixture, `*R_UNIT 1 OHM`, a resistor
  *loop* `n1:1→n1:2→n1:3→n1:1` — the BFS spanning-tree case, not a
  self-loop): parses to exactly 1 net, 6 caps, 7 resistors — pin
  those counts.
- Zero caps: `picorv32.guide.spef` contains `1 alu_out\[0\]:1 0`
  lines — parse keeps them as `0.0` entries (no special-casing;
  assert a known zero-cap node exists if pinpointable, else note in
  census that zero values occur).

## 4. What must stay green (regression contract)

- `readers::spef::tests` unit tests (all existing).
- `parses_the_gcd_routed_rcx_spef` (`nets.len()==269`, `clk` key).
- The SPEF gates in `sta/analysis.rs` + `sta/parasitics.rs` —
  unchanged *values*; reader changes must be parse-output-identical
  on already-passing files (verify by diffing `Debug`/serialized
  `Spef` before/after if any reader code moves — cheap insurance:
  a temporary `cargo test`-only dump or the smoke test's counts).
- `cargo test --workspace --profile verify`,
  `cargo clippy --workspace --all-targets -- -D warnings`.
