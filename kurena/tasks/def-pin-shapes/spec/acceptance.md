# Acceptance: def-pin-shapes

- [ ] Written DEF PINS sections emit `+ LAYER` geometry inside `+ PORT` for shape-carrying IO pins, with rectangles relative to the written placed point and absolute geometry preserved exactly.
- [ ] Pins without shapes produce byte-identical output to before the change.
- [ ] The round-trip unit test covers centered and non-centered rects and multiple `+ LAYER` entries; re-parsed absolute rects equal the originals.
- [ ] The test was demonstrated red without the emission (noted in commit or design doc).
- [ ] Regenerated goldens are limited to files whose written pins carry shapes; the regeneration is summarized with before/after evidence; no other golden moved.
- [ ] `cargo test --workspace --profile verify` passes; clippy lane passes with `-D warnings`.
- [ ] `[workspace.package] version` is `0.18.24`, bumped in the same commit as the functional change; `Cargo.lock` agrees.
- [ ] No changes outside the declared `## Files` list (plus the ticket's spec/design docs).
