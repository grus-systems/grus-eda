# perf-activity-cyclic — compiled Shannon evaluators (primary mechanism)

## Idea

`bool_expr::prob(e, p)` is a pure deterministic function: Shannon
expansion picking `lowest_var` at each step, leaf values from
`const_prob`, node value `px * p1 + (1.0 - px) * p0`. Every step —
`lowest_var`, both `cofactor` calls, `const_prob` — is a pure function
of the expr tree. Therefore the entire recursion is a pure function of
`e`, and evaluating a **precomputed copy of that recursion** performs
the identical f64 operations in the identical order → bit-identical
results, minus all per-eval allocation and re-derivation.

`sensitivity(e, i, p)` reduces to `prob(diff_i, p)` where
`diff_i = fold(Xor(cofactor(e,i,false), cofactor(e,i,true)))` is fixed
per `(e, i)` — compile `diff_i` the same way.

## Where the code lives

`crates/grus-eda-core/src/bool_expr.rs` — new `pub(crate)` API. The
compiler must call the module-private `cofactor`, `lowest_var`,
`const_prob` to guarantee it mirrors `prob_rec`; putting it in the
same module keeps one source of truth for the arithmetic. Only
`activity.rs` consumes `prob`/`sensitivity` (`liberty.rs` uses
`parse`), so this is a two-file change.

```rust
/// Arena-compiled Shannon evaluator — bit-identical to `prob`.
pub(crate) struct CompiledExpr {
    nodes: Vec<CompiledNode>,   // arena; index 0 = root convention or stored root
    root: u32,
}

enum CompiledNode {
    /// Var-free subtree: the `const_prob` value `prob_rec` would return.
    Leaf(f64),
    /// `var` = lowest_var of the source expr; `then` = cofactor(v, true)
    /// branch (weight px), `els` = cofactor(v, false) branch (weight 1-px).
    Split { var: u16, then: u32, els: u32 },
}
```

API (names indicative — implementer picks):

- `CompiledExpr::of_prob(e: &BoolExpr) -> Option<Self>` — `None` when
  the compiled tree would exceed the `prob_rec` op budget (below).
- `CompiledExpr::of_sensitivity(e: &BoolExpr, i: usize) -> Option<Self>`
  — builds `diff_i` with *the same* cofactor+fold steps `sensitivity`
  uses, then compiles it. Refactor `sensitivity`'s diff construction
  into a shared private helper so compile and runtime cannot diverge.
- `eval(&self, p: &[f64]) -> Option<f64>` — `None` only if `p` is
  shorter than a referenced var index (unreachable by construction;
  kept for parity with `prob`'s `p.get(v)`).

## Compile algorithm — mirrors `prob_rec` exactly

```
compile(e, budget):
    if lowest_var(e) is None:  return Leaf(const_prob(e))     // no op consumed
    budget -= 1;  if budget < 0: return OVER_BUDGET
    v = lowest_var(e)
    f1 = cofactor(e, v, true);  f0 = cofactor(e, v, false)
    then = compile_node(f1);  els = compile_node(f0)
    return Split { var: v, then, els }

compile_node(e):                        // mirrors prob_rec's call sites
    if lowest_var(e) is None: return Leaf(const_prob(e))   // const_prob path, no op
    else: return compile(e, budget)                          // prob_rec path, 1 op
```

Op accounting: `prob_rec` decrements `ops` once per invocation, and is
invoked only on exprs that still contain a var (callers check
`lowest_var` first; var-free sides go to `const_prob` without an op).
So ops consumed == number of `Split` nodes. Compile counts `Split`
nodes against `MAX_OPS` per tree — identical bound, identical
exhaustion point. Each `prob()`/`sensitivity()` call gets a *fresh*
`MAX_OPS` budget at runtime, so each compiled tree gets its own
compile-time budget.

Eval (recursive; depth ≤ `MAX_VARS` = 32 since each split fixes one
variable — cofactor substitutes `Const` for it):

```
eval(node, p):
    Leaf(c)      → c
    Split{v,t,e} → { let px = p[v]; px * eval(t) + (1.0 - px) * eval(e) }
```

The node expression is textually `px * p1 + (1.0 - px) * p0` — the
same multiply/add order as `prob_rec`, so IEEE-754 results are
identical including signed-zero/NaN edge cases.

## Bit-identity argument (obligations, each checked by goldens)

1. **Same split order** — compile calls the same `lowest_var`; the
   cofactor trees are the same objects `prob_rec` would build
   (cofactor is deterministic).
2. **Same leaf values** — `const_prob` on identical var-free exprs.
3. **Same arithmetic** — one `px*t + (1-px)*e` per node, children
   evaluated independently (pure), so evaluation order cannot matter.
4. **Same `None` surface** — splits > `MAX_OPS` ⇒ compile returns
   `None` ⇒ fallback to runtime `prob`/`sensitivity`, which returns
   `None` → `CandEval::Unresolvable`, exactly as today. Compile
   success ⇒ runtime success (same op count, `p` always full-length:
   `p_in` covers every var or the eval already returned `Blocked`).
5. **Sensitivity parity** — `diff_i` built by the shared helper is
   the same expr `sensitivity` builds; its compiled tree evaluates
   `prob(diff_i, p)` bit-identically. `Const` diffs (unreferenced
   input) compile to `Leaf(0.0)` — matching `sensitivity`'s
   `Some(0.0)`.
6. **Accumulation order** — `d_out += d_i * s` iterates inputs in
   `p_in` order, unchanged; `p_out` feeds the same change test.

## Integration (`activity.rs`)

- `CombFunc` gains `compiled: Option<Rc<CompiledFunc>>` where
  `CompiledFunc { prob: CompiledExpr, sens: Vec<CompiledExpr> }`
  (`sens.len() == vars.len()`; index `i` is the var position —
  `p_in`/`input_nets` are built in parse var order, so `sens[i]`
  corresponds to `p_in[i]`).
- `comb_function_table` compiles per net but shares via
  `HashMap<SymbolId, Option<Rc<CompiledFunc>>>` keyed on the interned
  `function` symbol — same string ⇒ same parse ⇒ same expr ⇒ same
  trees; thousands of instances of `and2_1`/`mux2_1`/`dfxtp`-cone
  gates compile once. `input_nets` stays per-net (it is instance
  data); the trees depend only on expr var *indices*.
- `eval_producer` comb branch: gather `p_in`/`p` exactly as today,
  then `p_out = compiled.prob.eval(&p)` and per-input
  `s = compiled.sens[i].eval(&p)` when `compiled` is `Some`; on `None`
  run the existing `bool_expr::prob`/`sensitivity` calls unchanged.
  Both paths return the same `CandEval` for every input state.
- Compile is eager at table build: ~#unique-function compiles of
  small trees, one-time, amortized over ~3.3M evals. (Kahn phase,
  cyclic sweeps, and labeling all share `eval_producer`, so all
  speed up.)
- Seq-copy producers (`seq_funcs`) are untouched — already O(1).

## Cost model

Per comb eval today (debug): `k`-input gate ⇒ 1 `prob` + `k`
`sensitivity` ≈ `(k+1)` Shannon expansions, each with O(nodes×depth)
`cofactor` allocations → ~7 µs measured-implied. Compiled: `(k+1)`
arena walks of ≤ ~2^k nodes, no allocation → target ~0.1–0.5 µs.
Sweep-scan overhead (~6.6k × 512 cheap iterations) stays ~tens of ms.

## Unit-test spec (`bool_expr.rs` `#[cfg(test)]`)

Deterministic equivalence battery — no new deps, fixed inputs:

- Exprs: `"A&B"`, `"A|B"`, `"A^B"`, `"!A"`, `"(A0&!S)|(A1&S)"` (mux),
  `"(!A&B)|(A&!B)"` (xor SOP), `"(!A&!B)|(A&B)"` (xnor SOP),
  `"A&A"`, `"A|!A"`, `"A'"`, constants `"0"`/`"1"`, a var-free folded
  form, and one >`MAX_OPS`-budget expr (many vars) asserting
  `of_prob → None` and runtime `prob → None` (fallback parity).
- For each: `of_prob(e).eval(p).to_bits() == prob(e, p).to_bits()`
  and same for every `i` vs `sensitivity(e, i, p)` — over a fixed
  grid of `p` vectors (e.g. `{0.0, 0.5, 1.0}` per var plus a couple
  irrational-ish values like `0.37`, `0.83`).
- This is also the fail-proof anchor: any arithmetic drift turns it
  red before the goldens run.

## Explicitly not done

- No memoization across evals (inputs change every sweep — zero hit
  rate by construction).
- No approximation/quantization — keys and values stay exact.
- No change to `prob`/`sensitivity` themselves (other callers, if
  any appear later, keep working).
