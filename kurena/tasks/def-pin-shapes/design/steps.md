# def-pin-shapes — Steps

One commit: functional change + unit test + regenerated golden +
version bump (per `AGENTS.md`, patch bump `0.18.23 → 0.18.24` in the
same commit; `Cargo.lock` agrees via `cargo check`/`build`).

## Step 1 — Emit `+ LAYER` port shapes in `write_def_full`

`crates/grus-eda-core/src/readers/def.rs`, PINS loop at ~line 2048.
Restructure the per-pin tail: keep the `- name [+ NET] + DIRECTION +
USE SIGNAL` prefix shared; when `db.pin_io_rects[p]` is non-empty emit
`+ PORT` / `+ LAYER …` / `+ PLACED ( ox oy ) N ;` on separate lines per
`emit.md`; when empty keep the existing single-line push byte-identical.
Layer names via `tech_db.routing_layers` + `tech_db.strings` +
`escape_def_name`, mirroring the TRACKS block (~line 1988).

## Step 2 — Round-trip unit test

Add the fixture + test to `mod tests` in the same file per `tests.md`.
Run it green.

## Step 3 — Prove the test can fail

Neuter the emission (branch on `false`, or drop the `+ LAYER` loop),
re-run only the new test, confirm red on both the PINS-block literal
and the re-parse equality. Restore. Note the demonstration in the
commit message.

## Step 4 — Regenerate the golden

```
bash tests/designs/generate_cts_ours.sh gcd
```

Then `git status` / `git diff --stat`: expect only
`tests/designs/gcd/gcd.cts.ours.def` (PINS section only) and
`Cargo.toml`/`Cargo.lock` later. `gcd.cts.ours.report.json` must be
unchanged — if it moved, stop and investigate (the writer cannot
affect it). No other file under `tests/designs/` may move.

## Step 5 — Verify

```
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Watch the regression list in `tests.md` — CTS e2e STA numbers are
expected to move toward the reference (shapes now reach `pin_attach` on
the re-parsed DEF). If `test_gcd_cts_ours_def_deterministic` or an e2e
test fails, resolve per `tests.md` before committing; do not weaken
tolerances.

## Step 6 — Version bump + commit

`[workspace.package] version = "0.18.24"` in root `Cargo.toml`; run
`cargo check` so `Cargo.lock` records it. Stage explicit paths only:

- `crates/grus-eda-core/src/readers/def.rs`
- `tests/designs/gcd/gcd.cts.ours.def` (and `…report.json` only if it
  legitimately changed — it should not)
- `Cargo.toml`, `Cargo.lock`
- `kurena/tasks/def-pin-shapes/` (spec + design docs are pipeline
  artifacts and stay committed)

Commit message (Conventional Commits, English): `fix:` or `feat:` —
this restores DEF dialect the reference tools emit, so `fix:` fits;
subject like `fix: Emit IO pin port shapes in write_def_full PINS`.
Body: bullet the emission rule, the centered-case byte fidelity, the
red-test demonstration, the golden before/after summary (54 pins ×
1→4 lines, PINS-only diff, report.json unchanged), and the
`Co-Authored-By`/`Reviewed-By` trailers per repo rules.
