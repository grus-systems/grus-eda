# acceptance: drt-s4-posture-eval-head

- [ ] jpeg `--max-iters 2` legs on HEAD under both postures:
      unrouted nets/pins (`unrouted_kinds` split), iterations
      + extension windows, `route_ms`, DEF sha256 recorded in
      `docs/results.md` with committed extracts.
- [ ] DRC findings + antenna counts on both jpeg DEFs;
      per-net/per-rule diff via `drc_posture_diff.py` if the
      pair is comparable.
- [ ] aes decision-table row updated with the HEAD
      `drt-s4-drc-regression` numbers, eval row preserved as
      history with a dated correction note.
- [ ] Per-design recommendations re-issued with reasoning;
      jpeg verdict explicitly states whether keep-opt-in
      stands on HEAD evidence.
- [ ] Determinism spot-check done (jpeg s4 rerun or gcd s4
      fallback — choice and reason recorded).
- [ ] No routing-code changes; `--max-iters 2` cap stated.
- [ ] `cargo test --workspace --profile verify` + clippy
      `-D warnings` green.
- [ ] Long legs in main checkout `runs/` only.
