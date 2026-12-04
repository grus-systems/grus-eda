# steps — closeout work plan

Each step ends at a gate. No routing legs are required — all
measurement is done; this is record-keeping plus one unit pin.
Long legs are not planned; if one becomes necessary it runs
detached in the **main checkout** per overview.md.

## Step 1 — committed extracts (mechanical)

In the **main checkout**
(`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`), extract
the census lines from the two leg logs (docs.md §2 has the
filter and rationale):

- `tests/designs/picorv32/picorv32.drt.res-hist-mem.m1.log` ←
  `tests/designs/picorv32/runs/drt-res-hist-mem/route.log`
  (pre-fix attribution leg; killed in iter-6 search — expect
  iters 1–5 complete + iter-6 progress lines only if they
  match the filter, no emit block, no `guided=`).
- `tests/designs/picorv32/picorv32.drt.res-hist-mem.postfix.log`
  ← `tests/designs/picorv32/runs/drt-res-hist-mem-fix2/route.log`
  (post-fix leg; iters 1–8 + emit block + `drt: total`).

Gate: extract sizes sane (hundreds of lines, not thousands);
postfix extract's last lines are the emit block +
`drt: total 7475.283627042s`; m1 extract contains no `guided=`
line. Spot-check that no `drt:   net[…]` per-net lines or
`nets X/Y` progress spam leaked in.

## Step 2 — `docs/results.md` rewrite

Apply docs.md §1 exactly: replace the "Leg still in flight" /
"RAM floor (provisional)" / "in flight" tail of the
2026-12-04 entry with the completed-leg record — final census
line, iter-6/7/8 `drt: mem` rows, the footprint-vs-RSS story,
DEF digest, steered-default comparison, the explicit
counter-semantics paragraph, the intermediate-leg sentence, and
the corrected "What was run". Add the "(completed — see
2026-12-04 entry)" pointer to the 2026-12-03 entry's
"results pending" line.

Gate: every number in the entry traces to a committed extract
or the raw `runs/` logs; no "in flight"/"provisional"/
"pending" remains for this ticket; the counter paragraph
names `cl_pairs`/`cl_pair_evals`/`cl_seen_skips` explicitly.

## Step 3 — `docs/e6-drt.md` + `docs/status.md`

Apply docs.md §3–4: extend the §7 "Resident footprint"
(`GRUS_DRT_MEM`) paragraph with the shipped census fields,
mem.rs helpers, and post-fix bounds; correct the status.md
v0.18.5 posture line that still claims a RAM floor.

Gate: the e6 paragraph names every new field family and the
post-fix measured bound; status.md no longer says the retain
set "still exceeds 16 GB RAM" / "RAM floor documented".

## Step 4 — demand-equality unit pin

Apply tests.md: add the `cells_sorted`/`intersect_sorted`
demand-equality test in `maze.rs`'s `mod tests` (fixture seams
already exist — cheap path), prove-it-red once, then run
`cargo test --workspace --profile verify` and
`cargo clippy --workspace --all-targets -- -D warnings`.

Gate: pin green; verify suite + clippy green. No version bump —
test-module-only change (0.18.5 already covers this ticket's
code changes).

## Step 5 — commits

- `test:` commit — the maze.rs test-module pin alone.
- `docs:` commit — `docs/results.md` + `docs/e6-drt.md` +
  `docs/status.md` + both picorv32 extracts together (the
  extracts are the evidence the entry cites — same commit per
  the `.log` convention).

Gate: `git status` clean; both commits carry the agent trailer;
no files under `runs/` or `.kurena/` internals touched.

## Explicit non-goals for the implementer

- Do not re-run any routing leg — the record is complete;
  a leg re-run is out of scope and would take hours.
- Do not amend, rebase, or force-push the existing commits —
  the counter-semantics correction lives in results.md prose.
- Do not weaken or retune `ATTEMPT_CACHE_*`/`RES_HIST_*`
  constants, and do not touch production code in `maze.rs` —
  the only code change allowed is the test-module pin.
- Do not commit the multi-MB raw `route.log`s or the 6 MB DEF —
  extracts and the sha256 digest only.
