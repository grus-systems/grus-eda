# Steps — implementation order, verification, commits

Two commits: (1) mechanism + pins (one coupled functional change),
(2) docs + goldens + `results.md`. The golden regen between them
is evidence, not a separate commit — regenerated artifacts ride
commit 2 (or commit 1 if the routed output moves, since
`test_e2e_ours_def_deterministic_gcd` would otherwise fail).

Pre-change baseline (this worktree, recorded for the results
entry):

- gcd: `routed=189 unrouted=80` (NoPath=39, Unattachable=54),
  `iterations=8`, `iter_prov=6153,4534,4438,4438,4438,4438,4438,0`,
  `self_drc findings_total=0`, `route_ms=3732`,
  `notch_fills=342`, `digest=0xef2b3ff70271a2e9`.
- picorv32: `routed=4728 unrouted=2016` (NoPath=2225,
  Unattachable=1480), `iterations=8`, `self_drc findings_total=3`,
  `route_ms=8206939`, `notch_fills=15236`, `projected=134`.

## Step 1 — mechanism (commit 1)

1. `EdgeProbe::Rect` variant + `probe_collisions` replay arm
   (`probes.md` §1); derive `Debug, PartialEq`.
2. `stub_probe` helper; re-point `edge_probe`'s relax arm at it
   (§2) — output must stay byte-identical.
3. `attach_probes` helper + call in `route_one_net` after the
   `used_edges` loop (§3).
4. Doc comments: `EdgeProbe`, `NetOutcome::Routed`,
   `IterStat::prov_collisions` (§6).
5. `Cargo.toml` `workspace.package` 0.16.1 → 0.16.2 (same commit).

## Step 2 — pins (same commit)

6. Helper-level tests (`tests.md` §1).
7. `test_route_one_net_attach_probe_reject` — build the fixture
   incrementally: first a plain projected-pin route asserting the
   `Stub` probe appears (red pre-fix if run against stashed
   mechanism — or simply note the mechanism lands with the test),
   then add the facing pinshape + foreign mark for the Reject arm.
   Save the red-run output for `results.md` if a genuine
   red-before-fix run is feasible (stash the `attach_probes` call
   only — the variant/helper can stay).

## Step 3 — verify (same commit)

8. `cargo test --workspace --profile verify` — expect digest /
   unrouted-probe / e2e-golden failures wherever routed output
   moved; triage each as legitimate-move vs bug.
9. `cargo clippy --workspace --all-targets -- -D warnings`.
10. `cargo test --release -p grus-eda-core --test drt
    test_maze_census -- --nocapture` — record the new gcd
    `iter_prov`/census/digest numbers for `results.md`.

Commit 1: `fix: Probe attach and closure paints for provisional
collisions` — body enumerates the three paint classes, the
post-`Done` emission point (Reject leaves zero probes), the
`stub_probe` dedup, and the version bump.

## Step 4 — goldens + docs (commit 2)

11. `generate_drt_ours.sh gcd` → `check_drt_ours.sh gcd`
    (container — Colima per AGENTS.md; ask before the container
    leg if the environment lacks it). Regenerated
    `gcd.drt.ours.routed.def` + `gcd.drt.ours.reference.json`.
12. `generate_drt_ours.sh picorv32` (~2.3 h, detached) →
    `check_drt_ours.sh picorv32` →
    `picorv32.drt.ours.reference.json`.
13. Re-pin `GCD_ROUTE_DIGEST` / `PINNED_LEF_RESIDUALS` /
    unrouted-probe assertions only where the regenerated evidence
    demands it — each re-pin justified in `results.md`.
14. `docs/e6-drt.md` §7 probe paragraph; `docs/results.md` dated
    entry; `docs/status.md` E6 row if a named number moved.

Commit 2: `docs: Record attach-probe coverage + regenerated DRT
goldens`.

## Step 5 — results entry content

`docs/results.md` dated entry must carry, per acceptance:

- date, design, change summary;
- `iter_prov` per-iteration before/after for gcd and picorv32
  (the attach/closure hit delta);
- unrouted census before/after (routed/unrouted/kinds);
- self-DRC `findings_total` before/after — must not increase;
- `route_ms`, `notch_fills`, `projected`, digest;
- which golden legs ran (`--verify` arms named explicitly);
- Magic `lef_expressible`/`magic_only` outcome from the regenerated
  `*.reference.json` (any `PINNED_LEF_RESIDUALS` re-pin justified).

## §6 — Contingencies

- **picorv32 leg infeasible this session** (~2.3 h route +
  container): gcd legs + unit pins still land; record the
  picorv32 measurement as deferred-with-reason in `results.md`
  and leave `picorv32.drt.ours.reference.json` stale — but then
  `test_e2e_ours_reference_picorv32` stays green only while the
  committed golden matches the OLD router… it does not: the gate
  reads the committed JSON, not a fresh route, so a stale golden
  keeps passing vacuously. Flag this honestly — the picorv32
  numbers in `results.md` then come from the ignored
  `test_maze_census_picorv32` release run if executed, else marked
  untested. Prefer running the leg detached.
- **`iter_prov` grows a lot / `unrouted` moves sharply on gcd**:
  legitimate — attach collisions now re-queue their nets. Verify
  last-iteration `prov == 0` still holds and self-DRC did not
  increase before accepting; a self-DRC increase is a bug to
  diagnose, not a re-pin.
- **Reject fixture won't construct**: see `tests.md` §2 fallback —
  escalate rather than silently weaken the acceptance item.
- **Enum-size / `net_outcome_bytes` drift**: `GRUS_DRT_MEM`
  outcomes row may shift by probe count — expected, note in
  commit body if the mem census is quoted anywhere.
