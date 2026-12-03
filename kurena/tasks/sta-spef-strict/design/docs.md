# sta-spef-strict — docs

## `docs/results.md`

Append dated entries (English, AGENTS.md §2 — every comparison
recorded, failures kept):

1. **Probe entry** (Step 1): the OpenSTA measurements already taken
   at planning (min-path table, vertex arrivals/slews, pulse rows,
   Liberty census) plus the our-side dump tables — event fields and
   `score_view` picks at the diverging endpoints, `clock_state`/
   `unified_slew` at the ICG pins. Cite container image + inputs.
2. **Workstream B entry**: row count 22 → 21 both modes; moved
   `recognized_check_arcs` counts; census of `pulse_row_count` on
   other fixtures proving no collateral row loss.
3. **Workstream C entry**: root cause of the `gclk_net` slew/
   arrival divergence (ICG arc vs wire vs sink slew — whichever the
   probe localized), before/after vertex-state table vs OpenSTA,
   `pulse_width` `required_ns`/`actual_ns` deltas, and the
   `u_la0/D` hold-req/`hold_violations` resolution (or re-attribution
   with evidence).
4. **Workstream A entry**: the confirmed mechanism (parity vs
   event-field vs missing event), the fix, and per-endpoint deltas —
   especially `u_lb3/D.min`, `u_fa*`/`u_la*`/`u_lb*`/`u_lc4`/`y_*`
   min-side rows, `wns_min`/`tns_min`.
5. **Final entry**: strict field counts before/after per mode
   (baseline 19/98), wall time vs baseline, verify + clippy status,
   and any residual re-named with its own root cause.

## `docs/e3-sta.md`

Update the latch/borrow paragraph (~L284, ~L546): state that
min/hold-side launch pairing now scores each `ArrivalEvent` against
the capture-edge parities its masks name (port seeds carry both
parities — or whatever the probe confirmed), that `min_pulse_width`
checks are sequential-cell-only (ICG cells excluded, matching
OpenSTA's observable rule), and that propagated clock state through
clock-gating cells matches OpenSTA's vertex arrivals/slews under
SPEF. Point at the `results.md` entries; no claims beyond recorded
numbers.

## `docs/status.md`

- **E3 row**: update the `sta_edge/latch_parasitic` residual clause
  — strict residual reduced from 19/98 to the measured remainder
  (or zero); name whatever residual remains with its root cause.
  The `hold_violations` and `pulse_width` divergences get explicit
  resolution/re-attribution text.
- **Last-updated chain** (~L8): prepend the new version entry in
  the established `Last updated:` / `Previous:` format.

## Version

`0.17.6` → patch bump in the first functional commit
(`Cargo.toml` + `Cargo.lock`), per AGENTS.md §5.

## Files

- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `Cargo.toml`, `Cargo.lock`
