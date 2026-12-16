# steps — ordered work packages and commit plan

Measurement + artifact regeneration only. Every command below
is run from the worktree root
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda/.kurena/wt/e7-antenna-refresh`).
`PDK_TLEF`/`PDK_LEF` abbreviate the paths
`generate_drt_ours.sh` already resolves:

```
PDK_ROOT_DIR="${PDK_ROOT:-$HOME/.ciel}"
TLEF="$PDK_ROOT_DIR/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef"
LEF="$PDK_ROOT_DIR/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef"
```

## WP0 — pre-flight (no commit)

1. `git status` clean except `kurena/tasks/e7-antenna-refresh/`
   and `tests/designs/picorv32/__pycache__/` (untracked, ignore).
2. Inputs present:
   - `tests/designs/picorv32/picorv32.placed.def` (gitignored,
     seeded — record `shasum -a 256` + `stat -f %Sm` in the run
     record; it is the same artifact the v0.16.2 golden used),
     `picorv32.guide`, `picorv32.drt.reference.json`,
     `picorv32.drc.reference.json`;
   - `tests/designs/gcd/gcd.placed.def`, `gcd.guide`,
     `gcd.drt.reference.json`, `gcd.drc.reference.json`;
   - `$TLEF`, `$LEF`, `$PDK_ROOT_DIR/sky130A/libs.tech/magic/
     sky130A.magicrc`.
3. `docker info` succeeds (or the `mise exec docker-cli …`
   fallback path works) and `ghcr.io/librelane/librelane:3.0.16`
   is cached (`docker image inspect`). Colima start command per
   AGENTS.md §2 if needed — starting Colima is allowed, it is
   not a billable op.
4. `cargo build --release -p grus-eda` — warms the build the
   detached emit will reuse.
5. **Snapshot the committed gcd DEF for the diff** (the emit
   script overwrites it in place):
   `mkdir -p tests/designs/gcd/runs/drt-ours &&
    git show HEAD:tests/designs/gcd/gcd.drt.ours.routed.def \
      > tests/designs/gcd/runs/drt-ours/gcd.drt.ours.prev.def`
6. Cheap oracle — does the committed gcd DEF still match a
   fresh emit at HEAD?
   `cargo test -p grus-eda-core --test drt
    test_e2e_ours_def_deterministic_gcd`
   (debug profile is fine for the signal; the emit inside the
   test is the same route). Red here predicts WP2 produces a
   DEF diff; green predicts byte-identical. Record the result
   either way — it is the first determinism datapoint.

## WP1 — picorv32 emit, detached (the long pole; start first)

```
mkdir -p tests/designs/picorv32/runs/drt-ours
nohup bash tests/designs/generate_drt_ours.sh picorv32 \
  > tests/designs/picorv32/runs/drt-ours/emit-driver.log 2>&1 &
echo $! > tests/designs/picorv32/runs/drt-ours/emit-driver.pid
```

- No `--verify` (decisions.md §1). The script builds release
  (no-op after WP0), runs `grus-eda drt` with the default
  posture on `picorv32.placed.def` + `picorv32.guide`, writes
  `picorv32.drt.ours.routed.def` (gitignored) and tees the
  census to `runs/drt-ours/picorv32.drt.ours.log`, then prints
  `OURS-SHA <sha256>`.
- Poll `tail -f tests/designs/picorv32/runs/drt-ours/
  picorv32.drt.ours.log` / the driver log. Expected wall
  clock: order of the v0.16.2 `route_ms=2,755,283` (~46 min) —
  could be more or less on this host; do not kill it for
  slowness alone.
- While it runs, proceed with WP2–WP4(gcd). CPU contention
  inflates `route_ms` but not correctness — record that the
  emit overlapped the gcd legs in the run record.
- **Exit handling**: `OURS-SHA` printed → WP3(picorv32) later.
  Nonzero exit / no DEF → capture `tail -50` of both logs into
  the run record; this is the spec's "cannot complete" arm —
  land gcd + pending note with the exact repro command
  (`bash tests/designs/generate_drt_ours.sh picorv32`), do not
  proceed to check_drt_ours.sh picorv32.

## WP2 — gcd emit + verify (minutes)

```
bash tests/designs/generate_drt_ours.sh gcd --verify \
  | tee tests/designs/gcd/runs/drt-ours/emit-driver.log
```

- Produces/overwrites `gcd.drt.ours.routed.def` (committed),
  `runs/drt-ours/gcd.drt.ours.log`, `gcd.drt.ours.rerun.def`
  + `.rerun.log`; expects `OURS-DETERMINISTIC <sha>` — a
  mismatch is a route/emit nondeterminism bug: stop, record,
  do not commit (AGENTS lesson 7 applies — the script already
  proved the test can fail).
- **DEF diff vs WP0 snapshot**:
  `cmp tests/designs/gcd/runs/drt-ours/gcd.drt.ours.prev.def \
       tests/designs/gcd/gcd.drt.ours.routed.def`
  - identical → no DEF diff to explain; the committed DEF
    stays byte-identical, only the JSON refreshes.
  - differ → per-net attribution (measurement.md §DEF-diff):
    which nets' routed geometry moved, then map to the
    intervening `git log 02d6ce4..HEAD -- crates/grus-eda-core/
    src/drt crates/grus-eda/src/main.rs` candidates. Every
    moved net class must be named in the results.md entry;
    an unattributable divergence is a stop condition.

## WP3 — check legs (container; minutes each)

```
bash tests/designs/check_drt_ours.sh gcd
bash tests/designs/check_drt_ours.sh picorv32   # after WP1 lands
```

- Each self-reinvokes inside `librelane:3.0.16` (repo `/work`,
  PDK `/pdk`), runs steps A–E, rewrites
  `<d>.drt.ours.reference.json`. Watch for the `DRC-SUMMARY`
  line and `Wrote …` — a `fail()` abort names the broken
  expectation; do not patch the script to pass.
- After each: `git diff --stat tests/designs/<d>/<d>.drt.ours.
  reference.json` and record `input_def_sha_prefix` == the
  first 16 hex of the emit's `OURS-SHA` (the script prints the
  full sha256; the JSON stamps `sha256(...)[:16]`) and
  `input_def_size_bytes` == the DEF size — the golden must
  score the measured file, not a re-emit.
- `runs/drt-ours/runtime.json` per design → transcribe into
  results.md (antenna / magic_ours / magic_placed /
  magic_broken / assembly seconds).

## WP4 — `grus-eda drc` on the new ours DEFs (host, minutes)

```
target/release/grus-eda drc --tlef "$TLEF" --lef "$LEF" \
  --def tests/designs/gcd/gcd.drt.ours.routed.def \
  --json tests/designs/gcd/runs/drt-ours/grus_drc.gcd.json \
  | tee tests/designs/gcd/runs/drt-ours/grus_drc.gcd.log

target/release/grus-eda drc --tlef "$TLEF" --lef "$LEF" \
  --def tests/designs/picorv32/picorv32.drt.ours.routed.def \
  --json tests/designs/picorv32/runs/drt-ours/grus_drc.picorv32.json \
  | tee tests/designs/picorv32/runs/drt-ours/grus_drc.picorv32.log
```

- The `antenna <design>: N net violations, M pin violations`
  stdout line + the JSON `antenna` block (`violating_nets`,
  `violating_pins`, per-net pins/layers/ratios) are the §20
  numbers. `antenna: unavailable` + `antenna_error` is a
  refusal — record it, do not treat as zero.
- Per-net join vs the same DEF's `openroad.antenna_per_net`
  (measurement.md §join). Record exact-match or the divergent
  net list.
- These JSONs stay in gitignored `runs/` — never committed.

## WP5 — dependent-golden repin (conditional)

After WP3, compare each new JSON's `magic.lef_expressible`
nonzero `ours` counts against `PINNED_LEF_RESIDUALS`
(`tests/drt.rs:8277`) and the strict `ours == placed` rule:

- counts unchanged → no edit.
- counts moved → update the pin tuples **and** the stale
  comments (the `v0.12.9`/`505baea2f937702f`/`unrouted=2016`
  citations at `tests/drt.rs:8614-8619` and the pin comment at
  8272-8276) to the new emit's version/sha/census, in the same
  commit as the regenerated JSON. Mechanism-named residual
  classes (`li.3` masked-layer, `met1.2` same-net pin-access
  clusters) are re-verified against the new numbers, not
  blindly re-pinned — if a *new* rule id appears or a pinned
  class changes mechanism, that is a finding for results.md.
- `cargo test -p grus-eda-core --test drt e2e_ours` must then
  pass (covers `test_e2e_ours_reference_{gcd,picorv32}` and
  `test_e2e_ours_def_deterministic_gcd`).
- `gcd_drt_ours_counts` (`drc/antenna.rs:1000`) asserts 0/0 on
  the committed gcd DEF — if the new emit yields nonzero
  antenna violations the test goes red; that is a correctness
  finding to record (the conditional clause), not a number to
  edit.

## WP6 — docs (after all numbers are final)

- `docs/results.md` — new dated entry per docs.md §results.
- `docs/e7-drc.md` §20 — replace the "antenna surface
  untested" residual per docs.md §e7.
- `docs/e6-drt.md` §9 — picorv32 paragraph status refresh
  (v0.16.2 → this emit) per docs.md §e6.
- `docs/status.md` — E7 row tail + numbered item 4 clause +
  Last-updated prepend per docs.md §status.
- `kurena/tasks/e7-antenna-refresh/design/run-record.md` —
  commands run, wall times, sha256s, verify arms, decisions
  taken, anything skipped and why.

## WP7 — gate

```
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both must be green in the worktree. No version bump (artifact
+ docs + test-pin refresh only; `Cargo.toml` untouched).

## Commit plan (one ticket ≈ coherent commits)

| # | contents | trigger |
|---|---|---|
| C1 | `gcd.drt.ours.routed.def` (only if bytes differ) + `gcd.drt.ours.reference.json` + `tests/drt.rs` repin/comments if moved | WP2+WP3(gcd)+WP5(gcd) done |
| C2 | `picorv32.drt.ours.reference.json` + `tests/drt.rs` repin if moved | WP1+WP3(picorv32)+WP5(picorv32) done; or the pending-note variant if WP1 failed |
| C3 | `docs/results.md`, `docs/e7-drc.md`, `docs/e6-drt.md`, `docs/status.md`, `design/run-record.md` | all numbers final |

If picorv32 cannot complete: C1 + C3 (with the pending leg +
repro command recorded) — the acceptance's explicit fallback.

## Failure / stall protocol

- picorv32 emit still running near end of window → leave it
  detached, land C1+C3 with pending note + repro command; the
  DEF/logs remain in `runs/` for a later pickup.
- `check_drt_ours.sh` step-E `fail()` → read the named
  expectation; structural breaks (missing markers, census-join
  failure, unclassified-name allowlist) are findings — record
  and stop that leg, do not weaken the script.
- gcd DEF diff unattributable → stop before committing the DEF;
  record the per-net diff in the run record and report.
- Any step needing a permission not yet granted (new tool
  install, billable op, push) → batch into the final
  permission list; nothing here should require one.
