//! Liberty `function` expression evaluator for activity propagation.
//!
//! Computes, under input independence, the exact `P(f = 1)` of a gate
//! function and each input's sensitization probability `P(∂f/∂x_i)` —
//! the measured M1 local-marginal model (docs/results.md 2026-11-21 N7).
//! Evaluation is Shannon expansion with eager constant folding: exact for
//! arbitrary expressions (repeated literals included — `"(!A&B)|(A&!B)"`
//! is sky130's literal `xor2` form), and identical to the per-operator
//! product rules on the once-per-variable forms.
//!
//! Everything is total: malformed input parses `None`, and parse-time
//! recursion-depth (`!`/`(` descent) and AST-node caps plus a variable
//! bound keep pathological strings from blowing the stack — the node cap
//! then covers every recursive consumer (`cofactor`, `lowest_var`,
//! `const_prob`), while `MAX_OPS` bounds Shannon *work*, not stack.
//! Consumers keep the `Default` fill on `None`.

/// Grammar (`! > & > ^ > |`, left-associative; `+` is OR, `*` is AND,
/// `'` postfix is NOT — the sky130 `function` alphabet plus the Liberty
/// alternates):
///
/// ```text
/// expr    := or
/// or      := xor (('|' | '+') xor)*
/// xor     := and ('^' and)*
/// and     := unary (('&' | '*') unary)*
/// unary   := '!' unary | postfix
/// postfix := atom '\''*
/// atom    := '(' expr ')' | ident | '0' | '1'
/// ident   := [A-Za-z_][A-Za-z0-9_.$]*
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum BoolExpr {
    Const(bool),
    /// Index into the caller's input list (first-use order of `parse`'s
    /// returned var names).
    Var(u16),
    Not(Box<BoolExpr>),
    And(Box<BoolExpr>, Box<BoolExpr>),
    Or(Box<BoolExpr>, Box<BoolExpr>),
    Xor(Box<BoolExpr>, Box<BoolExpr>),
}

/// Distinct variables a parsed expression may name.
pub const MAX_VARS: usize = 32;
/// Parser recursion depth (`!` unary chains and `(` descents). Nodes are
/// constructed only on the way back out of these calls, so a node count
/// cannot bound this case — `"!" * 100_000 + "A"` would overflow the
/// stack before any node exists.
const MAX_DEPTH: usize = 64;
/// Total AST nodes built during one `parse`. AST depth ≤ node count, so
/// this one bound covers both the iterative `'` postfix chain (deep
/// trees without parser recursion) and every recursive consumer —
/// `cofactor`, `lowest_var`, `const_prob` all recurse to AST depth.
const MAX_NODES: usize = 2048;
/// Total node evaluations allowed across one `prob`/`sensitivity` call —
/// the Shannon recursion is exponential in the worst case (work bound,
/// not stack: `prob_rec` depth is ≤ `MAX_VARS` since each level fixes
/// one variable). The bound exists so a pathological string cannot hang
/// the caller.
const MAX_OPS: usize = 1_000_000;

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    vars: Vec<String>,
    depth: usize,
    nodes: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn ident_var(&mut self, name: &str) -> u16 {
        if let Some(i) = self.vars.iter().position(|v| v == name) {
            return i as u16;
        }
        self.vars.push(name.to_string());
        (self.vars.len() - 1) as u16
    }

    /// One `BoolExpr` construction; trips `None` past `MAX_NODES`.
    fn bump(&mut self) -> Option<()> {
        self.nodes += 1;
        (self.nodes <= MAX_NODES).then_some(())
    }

    /// One recursive-descent call (`!`/`(`); trips `None` past
    /// `MAX_DEPTH`. Restored on exit.
    fn descend(&mut self, f: impl FnOnce(&mut Self) -> Option<BoolExpr>) -> Option<BoolExpr> {
        self.depth += 1;
        let r = if self.depth <= MAX_DEPTH { f(self) } else { None };
        self.depth -= 1;
        r
    }

    fn atom(&mut self) -> Option<BoolExpr> {
        match self.peek()? {
            b'(' => {
                self.pos += 1;
                let e = self.descend(|p| p.expr())?;
                self.eat(b')').then_some(e)
            }
            b'0' | b'1' => {
                let c = self.bytes[self.pos];
                self.pos += 1;
                // A digit must not open a longer identifier-shaped token.
                if self
                    .bytes
                    .get(self.pos)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    return None;
                }
                self.bump()?;
                Some(BoolExpr::Const(c == b'1'))
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && matches!(
                        self.bytes[self.pos],
                        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'$'
                    )
                {
                    self.pos += 1;
                }
                let name = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                self.bump()?;
                Some(BoolExpr::Var(self.ident_var(name)))
            }
            _ => None,
        }
    }

    fn unary(&mut self) -> Option<BoolExpr> {
        if self.eat(b'!') {
            let inner = self.descend(|p| p.unary())?;
            self.bump()?;
            return Some(BoolExpr::Not(Box::new(inner)));
        }
        let mut e = self.atom()?;
        while self.eat(b'\'') {
            self.bump()?;
            e = BoolExpr::Not(Box::new(e));
        }
        Some(e)
    }

    fn and(&mut self) -> Option<BoolExpr> {
        let mut e = self.unary()?;
        while matches!(self.peek(), Some(b'&' | b'*')) {
            self.pos += 1;
            let rhs = self.unary()?;
            self.bump()?;
            e = BoolExpr::And(Box::new(e), Box::new(rhs));
        }
        Some(e)
    }

    fn xor(&mut self) -> Option<BoolExpr> {
        let mut e = self.and()?;
        while self.eat(b'^') {
            let rhs = self.and()?;
            self.bump()?;
            e = BoolExpr::Xor(Box::new(e), Box::new(rhs));
        }
        Some(e)
    }

    fn expr(&mut self) -> Option<BoolExpr> {
        let mut e = self.xor()?;
        while matches!(self.peek(), Some(b'|' | b'+')) {
            self.pos += 1;
            let rhs = self.xor()?;
            self.bump()?;
            e = BoolExpr::Or(Box::new(e), Box::new(rhs));
        }
        Some(e)
    }
}

/// Parses a Liberty `function` string; `vars` names each distinct
/// identifier in first-use order (each maps to one `Var` index). `None`
/// on any malformed input — empty, trailing garbage, unbalanced parens,
/// unknown tokens — and on input over the `MAX_DEPTH`/`MAX_NODES`/
/// `MAX_VARS` bounds.
pub fn parse(text: &str) -> Option<(BoolExpr, Vec<String>)> {
    let mut p = Parser {
        bytes: text.as_bytes(),
        pos: 0,
        vars: Vec::new(),
        depth: 0,
        nodes: 0,
    };
    let e = p.expr()?;
    if p.peek().is_some() || p.vars.len() > MAX_VARS {
        return None;
    }
    Some((e, p.vars))
}

/// Substitutes `Const(value)` for variable `v`, folding eagerly so
/// degenerate forms collapse (`A|!A` cofactored is `1|!1` → `1`).
fn cofactor(e: &BoolExpr, v: u16, value: bool) -> BoolExpr {
    match e {
        BoolExpr::Const(c) => BoolExpr::Const(*c),
        BoolExpr::Var(x) if *x == v => BoolExpr::Const(value),
        BoolExpr::Var(x) => BoolExpr::Var(*x),
        BoolExpr::Not(f) => match cofactor(f, v, value) {
            BoolExpr::Const(c) => BoolExpr::Const(!c),
            BoolExpr::Not(g) => *g,
            f => BoolExpr::Not(Box::new(f)),
        },
        BoolExpr::And(a, b) => fold(
            cofactor(a, v, value),
            cofactor(b, v, value),
            BoolExpr::And,
            |a, b| a && b,
            false,
        ),
        BoolExpr::Or(a, b) => fold(
            cofactor(a, v, value),
            cofactor(b, v, value),
            BoolExpr::Or,
            |a, b| a || b,
            true,
        ),
        BoolExpr::Xor(a, b) => match (cofactor(a, v, value), cofactor(b, v, value)) {
            (BoolExpr::Const(a), BoolExpr::Const(b)) => BoolExpr::Const(a != b),
            (BoolExpr::Const(false), x) | (x, BoolExpr::Const(false)) => x,
            (BoolExpr::Const(true), x) | (x, BoolExpr::Const(true)) => BoolExpr::Not(Box::new(x)),
            (a, b) if a == b => BoolExpr::Const(false),
            (a, b) => BoolExpr::Xor(Box::new(a), Box::new(b)),
        },
    }
}

/// And/Or folding: both-const → eval, the absorbing const wins, the
/// neutral const drops, `x op x` → `x`.
fn fold(
    a: BoolExpr,
    b: BoolExpr,
    make: fn(Box<BoolExpr>, Box<BoolExpr>) -> BoolExpr,
    op: fn(bool, bool) -> bool,
    absorbing: bool,
) -> BoolExpr {
    match (a, b) {
        (BoolExpr::Const(a), BoolExpr::Const(b)) => BoolExpr::Const(op(a, b)),
        (BoolExpr::Const(c), x) | (x, BoolExpr::Const(c)) => {
            if c == absorbing {
                BoolExpr::Const(c)
            } else {
                x
            }
        }
        (a, b) if a == b => a,
        (a, b) => make(Box::new(a), Box::new(b)),
    }
}

/// The lowest-indexed free variable, `None` on a var-free expression.
fn lowest_var(e: &BoolExpr) -> Option<u16> {
    match e {
        BoolExpr::Const(_) => None,
        BoolExpr::Var(x) => Some(*x),
        BoolExpr::Not(f) => lowest_var(f),
        BoolExpr::And(a, b) | BoolExpr::Or(a, b) | BoolExpr::Xor(a, b) => {
            match (lowest_var(a), lowest_var(b)) {
                (Some(x), Some(y)) => Some(x.min(y)),
                (x, y) => x.or(y),
            }
        }
    }
}

fn prob_rec(e: &BoolExpr, p: &[f64], ops: &mut usize) -> Option<f64> {
    *ops = ops.checked_sub(1)?;
    let v = lowest_var(e)? as usize;
    let px = *p.get(v)?;
    let f1 = cofactor(e, v as u16, true);
    let f0 = cofactor(e, v as u16, false);
    // A cofactored side may still be trivially var-free after folding.
    let p1 = match lowest_var(&f1) {
        None => const_prob(&f1),
        Some(_) => prob_rec(&f1, p, ops)?,
    };
    let p0 = match lowest_var(&f0) {
        None => const_prob(&f0),
        Some(_) => prob_rec(&f0, p, ops)?,
    };
    Some(px * p1 + (1.0 - px) * p0)
}

/// Var-free evaluation; `lowest_var` returned `None` so every node is a
/// `Const` under the folding rules — any leftover structure is an error.
fn const_prob(e: &BoolExpr) -> f64 {
    match e {
        BoolExpr::Const(c) => *c as u8 as f64,
        BoolExpr::Var(_) => {
            // `lowest_var` gates every call — a `Var` reaching here is
            // a bug, not a reachable path.
            debug_assert!(false, "const_prob reached a Var — lowest_var gate");
            0.0
        }
        BoolExpr::Not(f) => 1.0 - const_prob(f),
        BoolExpr::And(a, b) => const_prob(a) * const_prob(b),
        BoolExpr::Or(a, b) => 1.0 - (1.0 - const_prob(a)) * (1.0 - const_prob(b)),
        BoolExpr::Xor(a, b) => {
            let (a, b) = (const_prob(a), const_prob(b));
            a + b - 2.0 * a * b
        }
    }
}

/// Exact `P(expr = 1)` under input independence, `p[i]` = `P(var i = 1)`.
/// A var-free expression reads `0.0`/`1.0` directly. `None` when the op
/// budget is exceeded or `p` is short.
pub fn prob(e: &BoolExpr, p: &[f64]) -> Option<f64> {
    // The budget resets per call — `sensitivity` calls `prob` internally,
    // so one gate evaluation can spend up to `(1 + n_inputs) * MAX_OPS`.
    // The bound is per-call work, not a shared per-gate budget; intended.
    let mut ops = MAX_OPS;
    match lowest_var(e) {
        None => Some(const_prob(e)),
        Some(_) => prob_rec(e, p, &mut ops),
    }
}

/// `f(x_i=0) ⊕ f(x_i=1)` as an expression — the diff `sensitivity`
/// evaluates. Shared by `sensitivity` and `CompiledExpr::of_sensitivity`
/// so the compiled tree and the runtime call can never diverge.
fn sensitivity_diff(e: &BoolExpr, i: usize) -> BoolExpr {
    let v = i as u16;
    let f0 = cofactor(e, v, false);
    let f1 = cofactor(e, v, true);
    match (f0, f1) {
        (BoolExpr::Const(a), BoolExpr::Const(b)) => BoolExpr::Const(a != b),
        (a, b) if a == b => BoolExpr::Const(false),
        (a, b) => BoolExpr::Xor(Box::new(a), Box::new(b)),
    }
}

/// `P(∂f/∂x_i)` — the probability input `i` is sensitized:
/// `prob(f(x_i=0) ⊕ f(x_i=1))`. `0.0` when `f` does not reference `i`.
/// `prob`'s `MAX_OPS` budget resets per call, so a single `sensitivity` —
/// and a gate's `(1 + n_inputs)` `prob`+`sensitivity` sweep — has a
/// per-call work bound, not a shared per-gate budget.
pub fn sensitivity(e: &BoolExpr, i: usize, p: &[f64]) -> Option<f64> {
    prob(&sensitivity_diff(e, i), p)
}

/// One node of a [`CompiledExpr`] arena: a `const_prob` leaf or a
/// Shannon split mirroring one `prob_rec` invocation.
enum CompiledNode {
    /// Var-free subtree: the value `prob_rec`/`const_prob` returns.
    Leaf(f64),
    /// `var` is the `lowest_var` `prob_rec` would pick; `then` is the
    /// `cofactor(v, true)` branch (weight `px`), `els` the
    /// `cofactor(v, false)` branch (weight `1 - px`).
    Split { var: u16, then: u32, els: u32 },
}

/// Arena-compiled Shannon evaluator — bit-identical to [`prob`] and
/// [`sensitivity`]. The recursion `prob_rec` walks is a pure function
/// of the expression, so precomputing it and evaluating the same
/// `px * p1 + (1.0 - px) * p0` arithmetic per node yields identical f64
/// results with no per-eval allocation or re-cofactoring. Compile
/// counts `Split` nodes against the same `MAX_OPS` budget `prob_rec`
/// spends ops on, so it returns `None` exactly where the runtime call
/// would exhaust its budget — the caller then falls back to
/// `prob`/`sensitivity`, preserving the `None` surface.
pub(crate) struct CompiledExpr {
    nodes: Vec<CompiledNode>,
    root: u32,
}

impl CompiledExpr {
    /// Compiles `prob(e, ·)`; `None` past the `MAX_OPS` node budget.
    pub(crate) fn of_prob(e: &BoolExpr) -> Option<Self> {
        Self::compile(e)
    }

    /// Compiles `sensitivity(e, i, ·)` = `prob(diff_i, ·)`; `None` past
    /// the `MAX_OPS` node budget.
    pub(crate) fn of_sensitivity(e: &BoolExpr, i: usize) -> Option<Self> {
        Self::compile(&sensitivity_diff(e, i))
    }

    /// `prob`'s value for this expression; `None` only when `p` is
    /// shorter than a referenced var index — unreachable by
    /// construction, kept for parity with `prob`'s `p.get(v)`.
    pub(crate) fn eval(&self, p: &[f64]) -> Option<f64> {
        eval_node(&self.nodes, self.root, p)
    }

    fn compile(e: &BoolExpr) -> Option<Self> {
        let mut c = Compiler {
            nodes: Vec::new(),
            ops: MAX_OPS,
        };
        let root = c.node(e)?;
        Some(Self {
            nodes: c.nodes,
            root,
        })
    }
}

struct Compiler {
    nodes: Vec<CompiledNode>,
    /// Remaining `prob_rec` op budget — one per `Split`, the same count
    /// `prob_rec` charges per invocation.
    ops: usize,
}

impl Compiler {
    fn push(&mut self, node: CompiledNode) -> u32 {
        let i = self.nodes.len() as u32;
        self.nodes.push(node);
        i
    }

    /// Mirrors the `lowest_var` guard at `prob_rec`'s call sites: a
    /// var-free subtree is a `const_prob` leaf with no op spent.
    fn node(&mut self, e: &BoolExpr) -> Option<u32> {
        match lowest_var(e) {
            None => Some(self.push(CompiledNode::Leaf(const_prob(e)))),
            Some(_) => self.split(e),
        }
    }

    /// Mirrors `prob_rec`: one op, then cofactor both sides of
    /// `lowest_var` and recurse on the var-ful ones.
    fn split(&mut self, e: &BoolExpr) -> Option<u32> {
        self.ops = self.ops.checked_sub(1)?;
        let v = lowest_var(e)?;
        let f1 = cofactor(e, v, true);
        let f0 = cofactor(e, v, false);
        let then = self.node(&f1)?;
        let els = self.node(&f0)?;
        Some(self.push(CompiledNode::Split {
            var: v,
            then,
            els,
        }))
    }
}

fn eval_node(nodes: &[CompiledNode], idx: u32, p: &[f64]) -> Option<f64> {
    match nodes[idx as usize] {
        CompiledNode::Leaf(c) => Some(c),
        CompiledNode::Split { var, then, els } => {
            let px = *p.get(var as usize)?;
            let p1 = eval_node(nodes, then, p)?;
            let p0 = eval_node(nodes, els, p)?;
            Some(px * p1 + (1.0 - px) * p0)
        }
    }
}

/// 3-valued (Kleene) evaluation: `vals[i]` is var `i`'s constant value,
/// `None` for non-constant inputs. Returns the output's definite value
/// or `None` when it depends on an unknown input — absorbing-element
/// semantics (`And` is `Some(false)` on any `Some(false)` input, `Or` is
/// `Some(true)` on any `Some(true)`; `Xor`/`Not` have no absorbing
/// element). Absorption is per-operator: `(A&B)|C` at `A = Some(false)`
/// is still `None` while `C` is unknown.
///
/// Used by `constant_cone`'s marking: `or(1,X)=1` and `and(0,X)=0` mark
/// outputs `constant` even with toggling other inputs — the measured
/// rule (docs/results.md 2026-11-21 N7 cp.def probe). Recursion is
/// bounded by `MAX_NODES` at parse; no counter of its own.
pub fn const_eval(e: &BoolExpr, vals: &[Option<bool>]) -> Option<bool> {
    match e {
        BoolExpr::Const(c) => Some(*c),
        BoolExpr::Var(x) => vals.get(*x as usize).copied().flatten(),
        BoolExpr::Not(f) => const_eval(f, vals).map(|v| !v),
        BoolExpr::And(a, b) => match (const_eval(a, vals), const_eval(b, vals)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        BoolExpr::Or(a, b) => match (const_eval(a, vals), const_eval(b, vals)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        BoolExpr::Xor(a, b) => match (const_eval(a, vals), const_eval(b, vals)) {
            (Some(a), Some(b)) => Some(a != b),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(text: &str) -> (BoolExpr, Vec<String>) {
        parse(text).unwrap_or_else(|| panic!("`{text}` should parse"))
    }

    #[test]
    fn test_grammar_operators_and_precedence() {
        let (e, vars) = parse_ok("!A&B|C");
        assert_eq!(
            e,
            BoolExpr::Or(
                Box::new(BoolExpr::And(
                    Box::new(BoolExpr::Not(Box::new(BoolExpr::Var(0)))),
                    Box::new(BoolExpr::Var(1))
                )),
                Box::new(BoolExpr::Var(2))
            )
        );
        assert_eq!(vars, ["A", "B", "C"]);

        // XOR binds tighter than OR, looser than AND: `A^B|C&D` = (A^B)|(C&D).
        let (e, _) = parse_ok("A^B|C&D");
        assert!(matches!(e, BoolExpr::Or(_, _)));
        // First-use order is the var order.
        let (_, vars) = parse_ok("(A0&!S)|(A1&S)");
        assert_eq!(vars, ["A0", "S", "A1"]);
        // Alternates: `+` is OR, `*` is AND, `'` postfix is NOT.
        let (e, vars) = parse_ok("!VPWR + VGND");
        assert!(matches!(e, BoolExpr::Or(_, _)));
        assert_eq!(vars, ["VPWR", "VGND"]);
        let (e, _) = parse_ok("(CLK*M0)");
        assert!(matches!(e, BoolExpr::And(_, _)));
        let (e, _) = parse_ok("A'");
        assert!(matches!(e, BoolExpr::Not(_)));
        // Constants and whitespace.
        assert_eq!(parse_ok(" 0 ").0, BoolExpr::Const(false));
        assert_eq!(parse_ok(" ( 1 ) ").0, BoolExpr::Const(true));
    }

    #[test]
    fn test_grammar_rejects_malformed() {
        for bad in [
            "", " ", "(", ")", "(A", "A)", "A B", "&A", "A&", "A|", "!|A", "A!B",
            "A'B'", "01", "( )", "A#B",
        ] {
            assert!(parse(bad).is_none(), "`{bad}` must not parse");
        }
    }

    #[test]
    fn test_prob_forms() {
        let (e, _) = parse_ok("A&B");
        assert!((prob(&e, &[0.55, 0.8]).unwrap() - 0.44).abs() < 1e-12);
        let (e, _) = parse_ok("A|B");
        assert!((prob(&e, &[0.55, 0.8]).unwrap() - 0.91).abs() < 1e-12);
        // Repeated literals: the per-operator product rules get these wrong.
        let (e, _) = parse_ok("A|!A");
        assert_eq!(prob(&e, &[0.3]), Some(1.0));
        let (e, _) = parse_ok("A&!A");
        assert_eq!(prob(&e, &[0.3]), Some(0.0));
        let (e, _) = parse_ok("A&A");
        assert_eq!(prob(&e, &[0.3]), Some(0.3));
        // sky130's literal xor2/xnor2 SOP forms.
        let (e, _) = parse_ok("(!A&B) | (A&!B)");
        assert!((prob(&e, &[0.55, 0.8]).unwrap() - 0.47).abs() < 1e-12);
        let (e, _) = parse_ok("(!A&!B) | (A&B)");
        assert!((prob(&e, &[0.55, 0.8]).unwrap() - 0.53).abs() < 1e-12);
        // Mux `(A0&!S)|(A1&S)` vs a hand truth table at A0=.7 A1=.4 S=.6:
        // P = 0.7*0.4 + 0.4*0.6 = 0.52 (the terms are disjoint).
        let (e, _) = parse_ok("(A0&!S)|(A1&S)");
        assert!((prob(&e, &[0.7, 0.6, 0.4]).unwrap() - 0.52).abs() < 1e-12);
        // Constants.
        let (e, _) = parse_ok("0");
        assert_eq!(prob(&e, &[]), Some(0.0));
        let (e, _) = parse_ok("1");
        assert_eq!(prob(&e, &[]), Some(1.0));
    }

    #[test]
    fn test_sensitivity() {
        // AND: ∂f/∂a = b, ∂f/∂b = a.
        let (e, _) = parse_ok("A&B");
        assert_eq!(sensitivity(&e, 0, &[0.55, 0.8]), Some(0.8));
        assert_eq!(sensitivity(&e, 1, &[0.55, 0.8]), Some(0.55));
        // XOR: every input edge toggles the output.
        let (e, _) = parse_ok("A^B");
        assert_eq!(sensitivity(&e, 0, &[0.55, 0.8]), Some(1.0));
        assert_eq!(sensitivity(&e, 1, &[0.55, 0.8]), Some(1.0));
        // `A&A`: ∂f/∂a = 0⊕1.
        let (e, _) = parse_ok("A&A");
        assert_eq!(sensitivity(&e, 0, &[0.3]), Some(1.0));
        // Unreferenced input is never sensitized.
        let (e, _) = parse_ok("A");
        assert_eq!(sensitivity(&e, 1, &[0.3, 0.9]), Some(0.0));
        // Mux: ∂f/∂s = A0⊕A1 → P = .7+.4-2*.28 = 0.54.
        let (e, _) = parse_ok("(A0&!S)|(A1&S)");
        assert!((sensitivity(&e, 1, &[0.7, 0.6, 0.4]).unwrap() - 0.54).abs() < 1e-12);
    }

    #[test]
    fn test_const_eval() {
        // `vals` is indexed by var position in `parse`'s first-use order.
        let (e, _) = parse_ok("A&B");
        assert_eq!(const_eval(&e, &[Some(true), None]), None);
        assert_eq!(const_eval(&e, &[Some(false), None]), Some(false));
        assert_eq!(const_eval(&e, &[None, Some(false)]), Some(false));
        assert_eq!(const_eval(&e, &[Some(true), Some(true)]), Some(true));
        let (e, _) = parse_ok("A|B");
        assert_eq!(const_eval(&e, &[Some(true), None]), Some(true));
        assert_eq!(const_eval(&e, &[Some(false), None]), None);
        assert_eq!(const_eval(&e, &[Some(false), Some(false)]), Some(false));
        // `Xor`/`Not` have no absorbing element.
        let (e, _) = parse_ok("A^B");
        assert_eq!(const_eval(&e, &[Some(true), None]), None);
        assert_eq!(const_eval(&e, &[Some(false), Some(true)]), Some(true));
        let (e, _) = parse_ok("!A");
        assert_eq!(const_eval(&e, &[Some(true)]), Some(false));
        assert_eq!(const_eval(&e, &[None]), None);
        // A `Var` index past the slice is an unknown input, not a panic.
        let (e, _) = parse_ok("A&B");
        assert_eq!(const_eval(&e, &[Some(true)]), None);
        // Constants evaluate without inputs.
        let (e, _) = parse_ok("(1)");
        assert_eq!(const_eval(&e, &[]), Some(true));
        let (e, _) = parse_ok("0");
        assert_eq!(const_eval(&e, &[]), Some(false));
        // Absorption is per-operator: `(A&B)|C` at A = Some(false) gives
        // `Some(false)` on the And arm, which is neutral for the Or —
        // the output stays undecided while C is unknown.
        let (e, _) = parse_ok("(A&B)|C");
        assert_eq!(const_eval(&e, &[Some(false), None, None]), None);
        assert_eq!(const_eval(&e, &[Some(false), None, Some(true)]), Some(true));
        assert_eq!(
            const_eval(&e, &[Some(false), Some(true), Some(false)]),
            Some(false)
        );
        // A nested absorbing chain: `(A|B)&C` at A = Some(true) leaves
        // the And undecided on C.
        let (e, _) = parse_ok("(A|B)&C");
        assert_eq!(const_eval(&e, &[Some(true), None, None]), None);
        assert_eq!(
            const_eval(&e, &[Some(true), None, Some(false)]),
            Some(false)
        );
    }

    #[test]
    fn test_bounds() {
        // Over the variable bound: no hang, no panic.
        let text = (0..40)
            .map(|i| format!("x{i}"))
            .collect::<Vec<_>>()
            .join("&");
        assert!(parse(&text).is_none());
        // Short `p` slice is a caller bug we answer with `None`.
        let (e, _) = parse_ok("A&B");
        assert_eq!(prob(&e, &[0.5]), None);
    }

    /// Each parse cap converts a would-be stack overflow into `None` —
    /// none of these may abort (the spec's "total and bounded" line made
    /// executable). `descend` bounds `!`/`(` recursion; `bump` bounds
    /// AST size, which also bounds every recursive consumer.
    #[test]
    fn test_bound_trips_no_abort() {
        // `unary` recursion depth — the trailing `A` keeps the input
        // well-formed, so only the cap makes this fail.
        assert!(parse(&format!("{}A", "!".repeat(10_000))).is_none());
        // `atom` → `expr` recursion depth.
        assert!(parse(&format!("{}A", "(".repeat(10_000))).is_none());
        // Node bound: the `'` postfix chain builds a deep tree without
        // any parser recursion.
        assert!(parse(&format!("A{}", "'".repeat(10_000))).is_none());
        // Node bound: a flat `&` chain.
        assert!(parse(&format!("{}A", "A&".repeat(5_000))).is_none());
    }

    /// Compiled evaluators must reproduce `prob`/`sensitivity` bit for
    /// bit — `to_bits` comparison keeps NaN payloads and signed zeros
    /// honest. `p` grids cover the {0, 0.5, 1} corners exhaustively for
    /// ≤3-var exprs plus irrational-ish mixes.
    #[test]
    fn test_compiled_expr_bit_identical() {
        let texts = [
            "A&B",
            "A|B",
            "A^B",
            "!A",
            "(A0&!S)|(A1&S)",
            "(!A&B)|(A&!B)",
            "(!A&!B)|(A&B)",
            "A&A",
            "A|!A",
            "A'",
            "A",
            "0",
            "1",
            "(1&0)",
            "!(0|1)",
            "(A&B)|(!A&!B)",
        ];
        for text in texts {
            let (e, vars) = parse_ok(text);
            let n = vars.len();
            let mut ps: Vec<Vec<f64>> = vec![
                vec![0.5; n],
                vec![0.0; n],
                vec![1.0; n],
            ];
            for k in 0..4 {
                ps.push(
                    (0..n)
                        .map(|i| [0.37, 0.83, 0.5, 0.13][(i + k) % 4])
                        .collect(),
                );
            }
            if n <= 3 {
                for mask in 0..3usize.pow(n as u32) {
                    ps.push(
                        (0..n)
                            .map(|i| [0.0, 0.5, 1.0][(mask / 3usize.pow(i as u32)) % 3])
                            .collect(),
                    );
                }
            }
            let prob_c = CompiledExpr::of_prob(&e);
            let sens_c: Vec<Option<CompiledExpr>> = (0..n)
                .map(|i| CompiledExpr::of_sensitivity(&e, i))
                .collect();
            for p in &ps {
                assert_eq!(
                    prob_c.as_ref().and_then(|c| c.eval(p)).map(f64::to_bits),
                    prob(&e, p).map(f64::to_bits),
                    "prob({text}, {p:?})"
                );
                for (i, sc) in sens_c.iter().enumerate() {
                    assert_eq!(
                        sc.as_ref().and_then(|c| c.eval(p)).map(f64::to_bits),
                        sensitivity(&e, i, p).map(f64::to_bits),
                        "sensitivity({text}, {i}, {p:?})"
                    );
                }
            }
        }
    }

    /// The compile budget mirrors `prob_rec`'s `MAX_OPS` op count: a
    /// 20-var XOR chain's Shannon tree needs ~2^20 splits, so both the
    /// compiled form and the runtime call return `None` — the fallback
    /// parity the activity pass relies on.
    #[test]
    fn test_compiled_expr_budget_parity() {
        let text = (0..20)
            .map(|i| format!("x{i}"))
            .collect::<Vec<_>>()
            .join("^");
        let (e, vars) = parse_ok(&text);
        assert_eq!(vars.len(), 20);
        let p = vec![0.5; 20];
        assert!(CompiledExpr::of_prob(&e).is_none());
        assert!(prob(&e, &p).is_none());
        // 19 vars fit the budget (~2^19 splits) — compile succeeds and
        // still matches `prob` bit for bit.
        let text = (0..19)
            .map(|i| format!("x{i}"))
            .collect::<Vec<_>>()
            .join("^");
        let (e, _) = parse_ok(&text);
        let p = vec![0.37; 19];
        let c = CompiledExpr::of_prob(&e).expect("19-var xor compiles");
        assert_eq!(
            c.eval(&p).map(f64::to_bits),
            prob(&e, &p).map(f64::to_bits)
        );
    }

    /// sky130 `function` coverage: every `LibPin.function` string in
    /// `sky130_fd_sc_hd__tt_025C_1v80.lib` must parse; variables naming no
    /// pin of their own cell (PG forms like `!VPWR+VGND`, sequential `IQ`
    /// nodes) are the only recorded miss — the propagation pass counts
    /// them `unresolvable_functions`.
    #[test]
    fn test_sky130_function_coverage() {
        let hd = crate::test_support::sky130_hd();
        let lib_path =
            crate::test_support::require(hd.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
        let lib = crate::readers::load_liberty(&lib_path).expect("liberty");
        let mut decls = 0usize;
        let mut unparseable = 0usize;
        let mut funcs_with_unmapped_vars = 0usize;
        for cell in &lib.cells {
            let pins = lib.cell_pins(cell);
            for pin in pins {
                let Some(func) = pin.function else {
                    continue;
                };
                decls += 1;
                match parse(lib.strings.resolve(func)) {
                    Some((_e, vars)) => {
                        if vars.iter().any(|v| {
                            let Some(sym) = lib.strings.get(v) else {
                                return true;
                            };
                            !pins.iter().any(|p| p.name == sym)
                        }) {
                            funcs_with_unmapped_vars += 1;
                        }
                    }
                    None => unparseable += 1,
                }
            }
        }
        eprintln!(
            "sky130 function decls {decls}: unparseable {unparseable}, \
             unmapped-var {funcs_with_unmapped_vars}"
        );
        // The raw .lib holds 483 `function :` lines; `LibDb` keeps 448 of
        // them (pins the Liberty reader does not model are dropped), and
        // every kept decl parses with vars resolving to sibling pins.
        assert_eq!(unparseable, 0, "sky130 function decls must all parse");
        assert_eq!((decls, funcs_with_unmapped_vars), (448, 0));
    }
}
