# Steps — implementation order, verification, commits

Kurena-sized: one ticket ≈ one commit. Suggested split into 2–3
commits; each gate is a green suite.

## Step 0 — census (no code change, evidence for everything after)

1. Run the text-pass commands over every `*.spef` under
   `tests/designs/` (17 at planning time): section-keyword histogram,
   unit lines, `*D_NET`/`*CAP`/`*RES` arity, NAME_MAP counts, escape
   histogram, CRLF/value sanity. Save raw output to a scratch file —
   it becomes the census table's source.
2. Run the parse pass (the probe binary used at planning, or wait for
   the smoke test): per-file Ok/ms/nets/caps/res. Compare counts
   against `census.md`'s known-answer table — **any divergence is a
   finding** (file changed since planning? reader bug? name it).
3. Decide F1–F6 (`fixes.md`): expected outcome = F1 only. If the
   census surfaced an F6 construct, it jumps the queue — fix first,
   then re-run step 0's parse pass.

## Step 1 — reader fix if any (commit A, only if triggered)

4. F1: `*D_NET` arm bails when `current.is_some()`; unit pin
   (`*D_NET` without `*END` mid-file errors). Prove red pre-fix,
   green post (AGENTS §7 lesson 7). Version bump `0.17.1 → 0.17.2`
   in the same commit.
5. Any F6 fix: same discipline — unit pin per construct, red→green
   record, gate SPEFs re-verified (parse-output identical on
   previously-passing files).

## Step 2 — tests (commit B)

6. `crates/grus-eda-core/tests/spef.rs`: discovery + hard-required
   tracked six + per-file parse asserts + println table
   (`tests.md` §1).
7. Coupling verification: pinned spot-checks (§2a) + invariant sweep
   (§2b) on `picorv32.rcx.spef` and `gcd.rcx.spef`.
8. Construct pins (§3) — census-driven; each asserts a construct a
   committed file actually contains.
9. **Gate**: `cargo test --workspace --profile verify` green;
   clippy `-D warnings` clean. Run the spef-filtered tests first for
   fast iteration (`cargo test -p grus-eda-core --test spef`), then
   the workspace suite.

## Step 3 — docs + results entry (commit C, or fold into B)

10. `docs/results.md` dated entry per `docs.md` — census table,
    per-file parse table, coupling numbers, residuals, "what ran".
11. `docs/e3-sta.md` touch-up only if reader behavior changed.
12. Final gates + commit. If commits A and B both landed, C can be
    folded into B — keep the results entry with the last code change
    it describes.

## Verification checklist (maps to acceptance)

- [ ] census table in `docs/results.md` — step 0 output, all files
- [ ] every discovered `.spef` parses; per-file result+timing recorded
- [ ] coupling half-to-owner on `picorv32.rcx.spef`/`gcd.rcx.spef`
  with spot-check numbers (`0.000129859`, `5.04435e-06`, …)
- [ ] construct pins per observed construct; gate SPEFs unchanged
- [ ] `cargo test --workspace --profile verify` + clippy clean

## Risks / notes for the implementer

- **Discovery vs hard-require**: do not hardcode the 11 generated
  SPEFs — `*/runs/*` is absent on CI. Hard-require only the 6 tracked
  paths; discover the rest.
- **f32 equality in coupling asserts**: halves are `value / 2.0` —
  exact in binary floating point, but the *parsed* `value` is f32;
  compare stored f32 against `literal_f32 / 2.0` or use a `1e-9`
  absolute epsilon (values ~1e-4; f32 ulp ~1e-11 — epsilon is safe).
- **Pin fragility**: `picorv32.rcx.spef` is a regenerated artifact —
  the §2a pins may need re-pinning after regeneration; the §2b
  invariant sweep is the regeneration-robust leg. Say this in the
  test comments.
- **Do not "fix" the double-listing**: RCX writes each coupling under
  both nets' blocks; the resulting duplicate halves are *correct*
  (each net sees the full coupling value). The foreign first-node
  caps are dead islands handled downstream. This is observed
  behavior, not a bug — documenting it is the deliverable.
- **36 MB jpeg parse in tests**: ~120 ms release — fine; do not
  `#[ignore]` or truncate the file.
