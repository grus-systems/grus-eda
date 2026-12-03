# sta-launch-pairing — docs

## `docs/results.md`

Append dated entries (English, AGENTS.md §2 — every comparison
recorded, failures kept):

1. **Probe entry**: OpenSTA measurement tables (min-side both
   modes at `u_lb3/D`, `u_lb1/D`, `u_lc4/D`, `u_la2/D`; max-side
   spef at those plus `u_fa0/D`, `u_fa1/D`, `u_fb0/D`; `Q`-pin
   vertex arrivals both modes) + our-side dump tables (event
   fields, `(d,g)` candidates, `score_view` picks, `c0`/
   `clock_parity`/`check.edge`, borrow-arm census). Cite container
   image + inputs.
2. **Attribution entry**: the `probe.md` §C table realized —
   mechanism + evidence per residual family, before any fix.
3. **Fix entries** (one per mechanism/family): the change, the
   per-endpoint before/after deltas, strict residual recount vs
   `reference.json` both modes, wall-time delta on
   `borrow_cone_census`/`latch_parasitic` eval.
4. **Regression entry**: the `sta_edge/*` + design-golden sweep
   result — moved fields and their mechanism attribution.
5. **Final entry**: strict field counts before/after per mode
   (baseline 19/19, or 18 if `sta-pulse-width-row` landed first),
   verify + clippy status, residual re-named if any remains.

## `docs/e3-sta.md`

Update the `latch_parasitic` paragraph (~L546–553): state the
confirmed launch-pairing mechanism (parity masks / event field /
propagation gate — whichever the probe named), the resulting
strict residual (target: zero or a differently-named remainder),
and that `hold_violations`/`wns_min`/`tns_min` status. Point at
the `results.md` entries; no claims beyond recorded numbers.

## `docs/status.md`

- **E3 row**: update the `sta_edge/latch_parasitic` residual
  clause — strict residual vs OpenSTA golden, both modes, with
  the named mechanism(s) resolved. If a remainder exists it gets
  its own named cause, not a vaguer one.
- **Last-updated chain** (~L8): prepend the new version entry in
  the established `Last updated:` / `Previous:` format.

## Version

`0.18.2` → `0.18.3` patch bump in the first functional commit
(`Cargo.toml` + `Cargo.lock`), per AGENTS.md §5.

## Files

- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `Cargo.toml`, `Cargo.lock`
