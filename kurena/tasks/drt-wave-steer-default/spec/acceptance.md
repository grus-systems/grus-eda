# Acceptance — drt-wave-steer-default

- [ ] `grus-eda drt` with no steer flags produces the steered
      (RelativeMin) route; an opt-out flag exists and reproduces
      the pre-flip OFF digests byte-identically.
- [ ] Library-default decision recorded; every digest/census
      test pin explicitly states which route it expects;
      unsteered pins pass `wave_steer=false` explicitly.
- [ ] `wave_steer=false` and `OccMode::Disabled` byte-identical
      (digest pins hold); determinism + rayon contracts intact.
- [ ] `docs/status.md` posture updated to default-on with
      evidence pointers; e6 docs match shipped behavior;
      dated `docs/results.md` entry records the flip + JS/JO
      and CS/CO numbers; jpeg `--max-iters 2` limitation named.
- [ ] gcd smoke leg green with committed extract; picorv32
      default-path leg if runtime allows (incremental commits).
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
