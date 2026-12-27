//! Register bytecode VM for expressions (`plans/specs/formula-vm.md`).
//!
//! `Expr` remains the canonical AST for printing, static dependencies,
//! template rewriting (`map_refs`), and linear handle inversion. On first
//! evaluation, an expression compiles to a flat [`Program`] of register
//! instructions executed by [`Vm`] with zero per-node heap allocations,
//! zero `Arc` refcount churn on record field reads, inline `f64` fast paths,
//! pre-resolved built-in dispatch (`FuncId`), and pre-interned record shapes.

use crate::expr::{BinOp, EvalError, Expr, Leaf, MAX_DEPTH, MAX_WORK};
use crate::value::{RecordShape, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

macro_rules! named_enum {
    ($vis:vis enum $name:ident { $($var:ident => $lit:literal),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $name { $($var),* }
        impl $name {
            pub(crate) fn name(self) -> &'static str {
                match self { $(Self::$var => $lit),* }
            }
            pub(crate) fn from_name(s: &str) -> Option<Self> {
                match s { $($lit => Some(Self::$var),)* _ => None }
            }
        }
    };
}

named_enum!(pub(crate) enum Math1 {
    Abs => "abs", Floor => "floor", Ceil => "ceil", Round => "round",
    Sin => "sin", Cos => "cos", Tan => "tan", Asin => "asin", Acos => "acos", Atan => "atan",
    Sqrt => "sqrt", Log10 => "log10", Ln => "ln", Exp => "exp", Sinc => "sinc",
});

named_enum!(pub(crate) enum Math2 {
    Min => "min", Max => "max", Atan2 => "atan2", Pow => "pow", Hypot => "hypot",
});

named_enum!(pub(crate) enum FuncId {
    Abs => "abs", Floor => "floor", Ceil => "ceil", Round => "round",
    Min => "min", Max => "max", Clamp => "clamp", Lerp => "lerp", Scale => "scale",
    Sin => "sin", Cos => "cos", Tan => "tan", Asin => "asin", Acos => "acos", Atan => "atan", Atan2 => "atan2",
    Sqrt => "sqrt", Pow => "pow", Hypot => "hypot", Log10 => "log10", Ln => "ln", Exp => "exp", Sinc => "sinc", Sig => "sig",
    Fmt => "fmt", Sci => "sci", Str => "str",
    Series => "series", Range => "range", Step => "step", Len => "len", At => "at", First => "first", Last => "last",
    Sum => "sum", Mean => "mean", Interp => "interp",
    Where => "where", Sample => "sample", IsNan => "isnan", Kind => "kind", Concat => "concat",
    UnitOf => "unit_of", InUnit => "in_unit", Ease => "ease", Window => "window",
    Rgb => "rgb", Hsl => "hsl", Mix => "mix", Spectrum => "spectrum",
    Points => "points", Polygon => "polygon",
    Bezier => "bezier", Along => "along", AlongBand => "along_band", Blur => "blur",
    List => "list", Record => "record", Get => "get", Merge => "merge",
    Map => "map", Filter => "filter", FlatMap => "flat_map", Flatten => "flatten", Fold => "fold",
    MinBy => "min_by", MaxBy => "max_by", ArgMin => "argmin", ArgMax => "argmax",
    Any => "any", All => "all", Find => "find", Slice => "slice", Reverse => "reverse",
    SortBy => "sort_by", Zip => "zip", Enumerate => "enumerate", Unique => "unique",
    Fill => "fill", CumSum => "cumsum", Diff => "diff", Dot => "dot", Integrate => "integrate",
    Minimize => "minimize", Maximize => "maximize", SolveRoot => "solve_root",
    Grid => "grid", DistSeg => "dist_seg", PathLen => "path_len", PathAt => "path_at", PathTangent => "path_tangent",
    Deref => "deref",
});

#[derive(Clone, Debug)]
enum Op {
    LoadConst { dst: u16, idx: u16 },
    LoadLeaf { dst: u16, idx: u16 },
    LoadToken { dst: u16, idx: u16 },
    LoadCap { dst: u16, idx: u16 },
    Move { dst: u16, src: u16 },
    Neg { dst: u16, src: u16 },
    Not { dst: u16, src: u16 },
    Bin { op: BinOp, dst: u16, a: u16, b: u16 },
    GetField { dst: u16, src: u16, field: &'static str },
    GetCapField { dst: u16, cap: u16, field: &'static str },
    MakeRecord { dst: u16, shape: u16, base: u16 },
    MakeClosure { dst: u16, func: u16 },
    /// `iferror(value, fallback)`: run `func` (the value, compiled as a
    /// function of nothing) into `dst` and jump to `end`; on any error, go on
    /// to the fallback's code, which writes `dst`.
    Try { dst: u16, func: u16, end: u32 },
    Jump { target: u32 },
    JumpIfFalse { cond: u16, target: u32 },
    CallMath1 { func: Math1, dst: u16, a: u16 },
    CallMath2 { func: Math2, dst: u16, a: u16, b: u16 },
    CallBuiltin { func: FuncId, dst: u16, base: u16, argc: u16 },
    CallCap { dst: u16, cap: u16, base: u16, argc: u16 },
    Apply { dst: u16, callee: u16, base: u16, argc: u16 },
    UnknownFunc { idx: u16 },
    UnboundVar { idx: u16 },
    Return { src: u16 },
}

#[derive(Clone, Copy, Debug)]
enum CaptureFrom {
    Local(u16),
    Capture(u16),
    Leaf(u16),
    Token(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CaptureKey {
    Var(&'static str),
    Leaf(Leaf),
    Token(u16),
}

#[derive(Clone, Debug)]
struct CaptureSpec {
    from: CaptureFrom,
    key: CaptureKey,
}

#[derive(Clone, Debug)]
struct FuncProto {
    code: Box<[Op]>,
    arity: u16,
    num_regs: u16,
    params: Box<[&'static str]>,
    captures: Box<[CaptureSpec]>,
}

/// A compiled expression ready for repeated zero-overhead VM execution.
#[derive(Clone, Debug)]
pub struct Program {
    funcs: Box<[FuncProto]>,
    consts: Box<[Value]>,
    leaves: Box<[Leaf]>,
    tokens: Box<[Box<str>]>,
    shapes: Box<[(Arc<RecordShape>, Box<[u16]>)]>,
    unknowns: Box<[Box<str>]>,
    lambda_sources: Box<[Expr]>,
}

/// A closed function value (`x => body`): compiled code reference + captured
/// values. Evaluating a lambda copies only its captured values, never its AST.
#[derive(Clone)]
pub struct Closure {
    program: Arc<Program>,
    func: u16,
    captures: Arc<[Value]>,
}

impl fmt::Debug for Closure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Closure({self})")
    }
}

impl Closure {
    #[inline]
    pub fn arity(&self) -> usize {
        self.program.funcs[self.func as usize].arity as usize
    }

    #[inline]
    pub fn params(&self) -> &[&'static str] {
        &self.program.funcs[self.func as usize].params
    }

    /// Apply this closed function outside an active VM (e.g. `machine.rs`).
    pub fn apply(&self, args: &[Value]) -> Result<Value, EvalError> {
        let mut vm = Vm::new(&|_| None, None);
        vm.call_closure(self, args)
    }

    /// Apply a 1-arg closure across a slice of items sharing one `MAX_WORK` budget.
    pub fn apply_all(&self, items: &[Value]) -> Result<Vec<Value>, EvalError> {
        let mut vm = Vm::new(&|_| None, None);
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            out.push(vm.call_closure_1(self, item.clone())?);
        }
        Ok(out)
    }

    /// Cold path for `Display`: reconstruct closed AST substituting captured values.
    fn closed_body(&self, e: &Expr, bound: &[&'static str]) -> Expr {
        let proto = &self.program.funcs[self.func as usize];
        let cap = |key: &CaptureKey| proto.captures.iter().position(|c| c.key == *key).map(|i| self.captures[i].clone());
        match e {
            Expr::Ref(l) => cap(&CaptureKey::Leaf(*l)).map_or_else(|| e.clone(), Expr::Lit),
            Expr::Token(t) => self
                .program
                .tokens
                .iter()
                .position(|x| x.as_ref() == t.as_str())
                .and_then(|ti| cap(&CaptureKey::Token(ti as u16)))
                .map_or_else(|| e.clone(), Expr::Lit),
            Expr::Var(n) if !bound.contains(n) => cap(&CaptureKey::Var(*n)).map_or_else(|| e.clone(), Expr::Lit),
            Expr::Lit(_) | Expr::Const(_) | Expr::Var(_) => e.clone(),
            Expr::Neg(x) => Expr::Neg(Box::new(self.closed_body(x, bound))),
            Expr::Not(x) => Expr::Not(Box::new(self.closed_body(x, bound))),
            Expr::Bin(op, a, b) => Expr::Bin(*op, Box::new(self.closed_body(a, bound)), Box::new(self.closed_body(b, bound))),
            Expr::If(c, a, b) => Expr::If(Box::new(self.closed_body(c, bound)), Box::new(self.closed_body(a, bound)), Box::new(self.closed_body(b, bound))),
            Expr::Call(n, args) => Expr::Call(n.clone(), args.iter().map(|a| self.closed_body(a, bound)).collect()),
            Expr::Get(x, field) => Expr::Get(Box::new(self.closed_body(x, bound)), field),
            Expr::Lambda(ps, body) => {
                let all: Vec<&'static str> = bound.iter().chain(ps.iter()).copied().collect();
                Expr::Lambda(ps.clone(), Box::new(self.closed_body(body, &all)))
            }
            Expr::Apply(g, args) => Expr::Apply(Box::new(self.closed_body(g, bound)), args.iter().map(|a| self.closed_body(a, bound)).collect()),
            Expr::With(binds, body) => {
                let mut all = bound.to_vec();
                let mut out = Vec::with_capacity(binds.len());
                for (n, x) in binds {
                    out.push((*n, self.closed_body(x, &all)));
                    all.push(*n);
                }
                Expr::With(out, Box::new(self.closed_body(body, &all)))
            }
        }
    }
}

impl PartialEq for Closure {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.program, &other.program) && self.func == other.func {
            return self.captures == other.captures;
        }
        if self.params() != other.params() {
            return false;
        }
        let src_a = &self.program.lambda_sources[(self.func - 1) as usize];
        let src_b = &other.program.lambda_sources[(other.func - 1) as usize];
        self.closed_body(src_a, self.params()) == other.closed_body(src_b, other.params())
    }
}

impl fmt::Display for Closure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let proto = &self.program.funcs[self.func as usize];
        crate::expr::write_params(&proto.params, f)?;
        f.write_str(" => ")?;
        let src = &self.program.lambda_sources[(self.func - 1) as usize];
        self.closed_body(src, &proto.params).write(f, 0)
    }
}

// ---------------------------------------------------------------------------
// Compiler: Expr -> Program
// ---------------------------------------------------------------------------

fn too_large(what: &str) -> EvalError {
    EvalError::Type(format!("formula too large: too many {what}"))
}

fn as_u16(n: usize, what: &str) -> Result<u16, EvalError> {
    u16::try_from(n).map_err(|_| too_large(what))
}

fn as_u32(n: usize, what: &str) -> Result<u32, EvalError> {
    u32::try_from(n).map_err(|_| too_large(what))
}

fn const_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.to_bits() == y.to_bits(),
        (Value::Quantity { si: x, dim: dx }, Value::Quantity { si: y, dim: dy }) => dx == dy && x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

struct Scope {
    code: Vec<Op>,
    locals: Vec<(&'static str, u16)>,
    next_reg: u16,
    max_regs: u16,
    captures: Vec<CaptureSpec>,
}

impl Scope {
    fn new(params: &[&'static str]) -> Result<Scope, EvalError> {
        let n = as_u16(params.len(), "parameters")?;
        let locals = params.iter().enumerate().map(|(i, &p)| (p, i as u16)).collect();
        Ok(Scope { code: Vec::new(), locals, next_reg: n, max_regs: n, captures: Vec::new() })
    }

    fn alloc_reg(&mut self) -> Result<u16, EvalError> {
        self.reserve(1)
    }

    fn reserve(&mut self, n: u16) -> Result<u16, EvalError> {
        let base = self.next_reg;
        let next = self.next_reg.checked_add(n).ok_or_else(|| too_large("registers"))?;
        self.next_reg = next;
        self.max_regs = self.max_regs.max(next);
        Ok(base)
    }

    fn add_capture(&mut self, from: CaptureFrom, key: CaptureKey) -> Result<u16, EvalError> {
        if let Some(i) = self.captures.iter().position(|c| c.key == key) {
            return Ok(i as u16);
        }
        let i = as_u16(self.captures.len(), "captures")?;
        self.captures.push(CaptureSpec { from, key });
        Ok(i)
    }
}

struct Compiler {
    funcs: Vec<FuncProto>,
    consts: Vec<Value>,
    leaves: Vec<Leaf>,
    tokens: Vec<Box<str>>,
    shapes: Vec<(Arc<RecordShape>, Box<[u16]>)>,
    unknowns: Vec<Box<str>>,
    lambda_sources: Vec<Expr>,
    scopes: Vec<Scope>,
}

#[derive(Clone, Copy)]
enum VarLoc {
    Local(u16),
    Cap(u16),
}

impl Compiler {
    fn new() -> Compiler {
        Compiler {
            funcs: vec![FuncProto { code: Box::new([]), arity: 0, num_regs: 0, params: Box::new([]), captures: Box::new([]) }],
            consts: Vec::new(),
            leaves: Vec::new(),
            tokens: Vec::new(),
            shapes: Vec::new(),
            unknowns: Vec::new(),
            lambda_sources: Vec::new(),
            scopes: vec![Scope::new(&[]).expect("empty scope")],
        }
    }

    fn cur(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("at least one scope")
    }

    fn intern_const(&mut self, v: Value) -> Result<u16, EvalError> {
        if let Some(i) = self.consts.iter().take(64).position(|c| const_eq(c, &v)) {
            return Ok(i as u16);
        }
        let i = as_u16(self.consts.len(), "constants")?;
        self.consts.push(v);
        Ok(i)
    }

    fn intern_leaf(&mut self, leaf: Leaf) -> Result<u16, EvalError> {
        if let Some(i) = self.leaves.iter().position(|&l| l == leaf) {
            return Ok(i as u16);
        }
        let i = as_u16(self.leaves.len(), "references")?;
        self.leaves.push(leaf);
        Ok(i)
    }

    fn intern_token(&mut self, name: &str) -> Result<u16, EvalError> {
        if let Some(i) = self.tokens.iter().position(|t| t.as_ref() == name) {
            return Ok(i as u16);
        }
        let i = as_u16(self.tokens.len(), "tokens")?;
        self.tokens.push(name.into());
        Ok(i)
    }

    fn intern_unknown(&mut self, name: &str) -> Result<u16, EvalError> {
        let i = as_u16(self.unknowns.len(), "names")?;
        self.unknowns.push(name.into());
        Ok(i)
    }

    fn resolve_var(&mut self, depth: usize, name: &'static str) -> Result<Option<VarLoc>, EvalError> {
        if let Some(&(_, r)) = self.scopes[depth].locals.iter().rev().find(|&&(n, _)| n == name) {
            return Ok(Some(VarLoc::Local(r)));
        }
        if depth == 0 {
            return Ok(None);
        }
        let Some(outer) = self.resolve_var(depth - 1, name)? else {
            return Ok(None);
        };
        let from = match outer {
            VarLoc::Local(r) => CaptureFrom::Local(r),
            VarLoc::Cap(c) => CaptureFrom::Capture(c),
        };
        Ok(Some(VarLoc::Cap(self.scopes[depth].add_capture(from, CaptureKey::Var(name))?)))
    }

    fn capture_leaf(&mut self, depth: usize, leaf: Leaf) -> Result<u16, EvalError> {
        let leaf_idx = self.intern_leaf(leaf)?;
        let from = if depth == 1 { CaptureFrom::Leaf(leaf_idx) } else { CaptureFrom::Capture(self.capture_leaf(depth - 1, leaf)?) };
        self.scopes[depth].add_capture(from, CaptureKey::Leaf(leaf))
    }

    fn capture_token(&mut self, depth: usize, name: &str) -> Result<u16, EvalError> {
        let tok_idx = self.intern_token(name)?;
        let from = if depth == 1 { CaptureFrom::Token(tok_idx) } else { CaptureFrom::Capture(self.capture_token(depth - 1, name)?) };
        self.scopes[depth].add_capture(from, CaptureKey::Token(tok_idx))
    }

    fn compile_operand(&mut self, e: &Expr) -> Result<u16, EvalError> {
        if let Expr::Var(name) = e {
            let depth = self.scopes.len() - 1;
            if let Some(VarLoc::Local(r)) = self.resolve_var(depth, name)? {
                return Ok(r);
            }
        }
        let dst = self.cur().alloc_reg()?;
        self.compile_into(e, dst)?;
        Ok(dst)
    }

    fn compile_args(&mut self, args: &[Expr]) -> Result<(u16, u16), EvalError> {
        let argc = as_u16(args.len(), "arguments")?;
        let base = self.cur().reserve(argc)?;
        let after = self.cur().next_reg;
        for (i, a) in args.iter().enumerate() {
            self.compile_into(a, base + i as u16)?;
            self.cur().next_reg = after;
        }
        Ok((base, argc))
    }

    fn compile_into(&mut self, e: &Expr, dst: u16) -> Result<(), EvalError> {
        let depth = self.scopes.len() - 1;
        match e {
            Expr::Lit(v) => {
                let idx = self.intern_const(v.clone())?;
                self.cur().code.push(Op::LoadConst { dst, idx });
            }
            Expr::Const(c) => {
                let idx = self.intern_const(Value::Number(c.value()))?;
                self.cur().code.push(Op::LoadConst { dst, idx });
            }
            Expr::Ref(l) => {
                let op = if depth == 0 { Op::LoadLeaf { dst, idx: self.intern_leaf(*l)? } } else { Op::LoadCap { dst, idx: self.capture_leaf(depth, *l)? } };
                self.cur().code.push(op);
            }
            Expr::Token(name) => {
                let op = if depth == 0 { Op::LoadToken { dst, idx: self.intern_token(name)? } } else { Op::LoadCap { dst, idx: self.capture_token(depth, name)? } };
                self.cur().code.push(op);
            }
            Expr::Var(name) => match self.resolve_var(depth, name)? {
                Some(VarLoc::Local(src)) if src != dst => self.cur().code.push(Op::Move { dst, src }),
                Some(VarLoc::Local(_)) => {}
                Some(VarLoc::Cap(idx)) => self.cur().code.push(Op::LoadCap { dst, idx }),
                None => {
                    let idx = self.intern_unknown(name)?;
                    self.cur().code.push(Op::UnboundVar { idx });
                }
            },
            Expr::Neg(inner) => {
                let saved = self.cur().next_reg;
                let src = self.compile_operand(inner)?;
                self.cur().code.push(Op::Neg { dst, src });
                self.cur().next_reg = saved;
            }
            Expr::Not(inner) => {
                let saved = self.cur().next_reg;
                let src = self.compile_operand(inner)?;
                self.cur().code.push(Op::Not { dst, src });
                self.cur().next_reg = saved;
            }
            Expr::Bin(op, a, b) => {
                let saved = self.cur().next_reg;
                let ra = self.compile_operand(a)?;
                let rb = self.compile_operand(b)?;
                self.cur().code.push(Op::Bin { op: *op, dst, a: ra, b: rb });
                self.cur().next_reg = saved;
            }
            Expr::Get(inner, field) => {
                let field = crate::sym::intern(field);
                if let Expr::Var(name) = inner.as_ref()
                    && let Some(VarLoc::Cap(cap)) = self.resolve_var(depth, name)?
                {
                    self.cur().code.push(Op::GetCapField { dst, cap, field });
                    return Ok(());
                }
                let saved = self.cur().next_reg;
                let src = self.compile_operand(inner)?;
                self.cur().code.push(Op::GetField { dst, src, field });
                self.cur().next_reg = saved;
            }
            Expr::If(c, a, b) => {
                let saved = self.cur().next_reg;
                let cond = self.compile_operand(c)?;
                let jfalse = self.cur().code.len();
                self.cur().code.push(Op::JumpIfFalse { cond, target: 0 });
                self.cur().next_reg = saved;
                self.compile_into(a, dst)?;
                self.cur().next_reg = saved;
                let jend = self.cur().code.len();
                self.cur().code.push(Op::Jump { target: 0 });
                let else_pc = as_u32(self.cur().code.len(), "instructions")?;
                self.compile_into(b, dst)?;
                self.cur().next_reg = saved;
                let end_pc = as_u32(self.cur().code.len(), "instructions")?;
                self.cur().code[jfalse] = Op::JumpIfFalse { cond, target: else_pc };
                self.cur().code[jend] = Op::Jump { target: end_pc };
            }
            Expr::With(binds, body) => {
                let saved_reg = self.cur().next_reg;
                let saved_locals = self.cur().locals.len();
                for (name, expr) in binds {
                    let r = self.cur().alloc_reg()?;
                    self.compile_into(expr, r)?;
                    self.cur().locals.push((*name, r));
                }
                self.compile_into(body, dst)?;
                self.cur().locals.truncate(saved_locals);
                self.cur().next_reg = saved_reg;
            }
            Expr::Lambda(params, body) => {
                let func_idx = as_u16(self.funcs.len(), "functions")?;
                let arity = as_u16(params.len(), "parameters")?;
                self.funcs.push(FuncProto {
                    code: Box::new([]),
                    arity,
                    num_regs: 0,
                    params: params.clone().into_boxed_slice(),
                    captures: Box::new([]),
                });
                self.lambda_sources.push((**body).clone());
                self.scopes.push(Scope::new(params)?);
                let res_reg = self.compile_operand(body)?;
                self.cur().code.push(Op::Return { src: res_reg });
                let scope = self.scopes.pop().expect("pushed");
                self.funcs[func_idx as usize] = FuncProto {
                    code: scope.code.into_boxed_slice(),
                    arity,
                    num_regs: scope.max_regs.max(arity),
                    params: params.clone().into_boxed_slice(),
                    captures: scope.captures.into_boxed_slice(),
                };
                self.cur().code.push(Op::MakeClosure { dst, func: func_idx });
            }
            Expr::Apply(g, args) => {
                let saved = self.cur().next_reg;
                if let Expr::Var(name) = g.as_ref()
                    && let Some(VarLoc::Cap(cap)) = self.resolve_var(depth, name)?
                {
                    let (base, argc) = self.compile_args(args)?;
                    self.cur().code.push(Op::CallCap { dst, cap, base, argc });
                    self.cur().next_reg = saved;
                    return Ok(());
                }
                let callee = self.compile_operand(g)?;
                let (base, argc) = self.compile_args(args)?;
                self.cur().code.push(Op::Apply { dst, callee, base, argc });
                self.cur().next_reg = saved;
            }
            Expr::Call(name, args) => self.compile_call(name, args, dst)?,
        }
        Ok(())
    }

    fn compile_call(&mut self, name: &str, args: &[Expr], dst: u16) -> Result<(), EvalError> {
        if name == "iferror" {
            if args.len() != 2 {
                return Err(EvalError::Arity { func: "iferror".to_owned(), expected: 2, got: args.len() });
            }
            // The value as a closure, so its errors (a failed read included)
            // stop at the `Try` instead of the whole formula.
            let saved = self.cur().next_reg;
            self.compile_into(&Expr::Lambda(Vec::new(), Box::new(args[0].clone())), dst)?;
            let Some(Op::MakeClosure { func, .. }) = self.cur().code.pop() else { unreachable!("a lambda compiles to MakeClosure") };
            let at = self.cur().code.len();
            self.cur().code.push(Op::Try { dst, func, end: 0 });
            self.cur().next_reg = saved;
            self.compile_into(&args[1], dst)?;
            self.cur().next_reg = saved;
            let end = as_u32(self.cur().code.len(), "instructions")?;
            self.cur().code[at] = Op::Try { dst, func, end };
            return Ok(());
        }
        if name == "record"
            && args.len() % 2 == 0
            && args.chunks(2).all(|p| matches!(&p[0], Expr::Lit(Value::Str(_) | Value::Enum(_))))
        {
            let names: Vec<&str> = args
                .chunks(2)
                .map(|p| match &p[0] {
                    Expr::Lit(Value::Str(s) | Value::Enum(s)) => s.as_str(),
                    _ => unreachable!(),
                })
                .collect();
            let field_count = as_u16(names.len(), "record fields")?;
            let shape = as_u16(self.shapes.len(), "record shapes")?;
            self.shapes.push(RecordShape::from_names("record", &names));
            let saved = self.cur().next_reg;
            let base = self.cur().reserve(field_count)?;
            let after = self.cur().next_reg;
            for (i, pair) in args.chunks(2).enumerate() {
                self.compile_into(&pair[1], base + i as u16)?;
                self.cur().next_reg = after;
            }
            self.cur().code.push(Op::MakeRecord { dst, shape, base });
            self.cur().next_reg = saved;
            return Ok(());
        }
        if args.len() == 1
            && let Some(func) = Math1::from_name(name)
        {
            let saved = self.cur().next_reg;
            let a = self.compile_operand(&args[0])?;
            self.cur().code.push(Op::CallMath1 { func, dst, a });
            self.cur().next_reg = saved;
            return Ok(());
        }
        if args.len() == 2
            && let Some(func) = Math2::from_name(name)
        {
            let saved = self.cur().next_reg;
            let a = self.compile_operand(&args[0])?;
            let b = self.compile_operand(&args[1])?;
            self.cur().code.push(Op::CallMath2 { func, dst, a, b });
            self.cur().next_reg = saved;
            return Ok(());
        }
        let Some(func) = FuncId::from_name(name) else {
            let saved = self.cur().next_reg;
            for a in args {
                let r = self.cur().alloc_reg()?;
                self.compile_into(a, r)?;
                self.cur().next_reg = saved;
            }
            let idx = self.intern_unknown(name)?;
            self.cur().code.push(Op::UnknownFunc { idx });
            return Ok(());
        };
        let saved = self.cur().next_reg;
        let (base, argc) = self.compile_args(args)?;
        self.cur().code.push(Op::CallBuiltin { func, dst, base, argc });
        self.cur().next_reg = saved;
        Ok(())
    }
}

/// Compile an `Expr` into a flat register bytecode [`Program`].
pub fn compile(expr: &Expr) -> Result<Program, EvalError> {
    let mut c = Compiler::new();
    let res = c.compile_operand(expr)?;
    c.cur().code.push(Op::Return { src: res });
    let top = c.scopes.pop().expect("top scope");
    c.funcs[0] = FuncProto {
        code: top.code.into_boxed_slice(),
        arity: 0,
        num_regs: top.max_regs.max(1),
        params: Box::new([]),
        captures: Box::new([]),
    };
    Ok(Program {
        funcs: c.funcs.into_boxed_slice(),
        consts: c.consts.into_boxed_slice(),
        leaves: c.leaves.into_boxed_slice(),
        tokens: c.tokens.into_boxed_slice(),
        shapes: c.shapes.into_boxed_slice(),
        unknowns: c.unknowns.into_boxed_slice(),
        lambda_sources: c.lambda_sources.into_boxed_slice(),
    })
}

// ---------------------------------------------------------------------------
// Virtual machine
// ---------------------------------------------------------------------------

pub(crate) struct Vm<'a> {
    regs: Vec<Value>,
    work: u64,
    depth: u32,
    read: &'a dyn Fn(Leaf) -> Option<Value>,
    tokens: Option<&'a BTreeMap<String, Leaf>>,
}

impl<'a> Vm<'a> {
    pub(crate) fn new(read: &'a dyn Fn(Leaf) -> Option<Value>, tokens: Option<&'a BTreeMap<String, Leaf>>) -> Vm<'a> {
        Vm { regs: Vec::with_capacity(32), work: 0, depth: 0, read, tokens }
    }

    #[inline]
    pub(crate) fn work(&self) -> u64 {
        self.work
    }

    #[inline]
    pub(crate) fn charge(&mut self, n: usize) -> Result<(), EvalError> {
        self.work = self.work.saturating_add(n as u64);
        if self.work > MAX_WORK {
            Err(EvalError::Type(format!("too much work: more than {MAX_WORK} elements or calls in one binding")))
        } else {
            Ok(())
        }
    }

    #[inline]
    fn enter_closure(&mut self, c: &Closure, argc: usize) -> Result<usize, EvalError> {
        let proto = &c.program.funcs[c.func as usize];
        if argc != proto.arity as usize {
            return Err(EvalError::Arity { func: c.to_string(), expected: proto.arity as usize, got: argc });
        }
        self.charge(1)?;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err(EvalError::Type(format!("functions nested more than {MAX_DEPTH} deep (does one call itself?)")));
        }
        let base = self.regs.len();
        self.regs.resize(base + proto.num_regs as usize, Value::Bool(false));
        Ok(base)
    }

    #[inline]
    fn finish_closure(&mut self, c: &Closure, base: usize) -> Result<Value, EvalError> {
        let res = self.exec_frame(&c.program, c.func as usize, &c.captures, base);
        self.regs.truncate(base);
        self.depth -= 1;
        res
    }

    pub(crate) fn call_closure(&mut self, c: &Closure, args: &[Value]) -> Result<Value, EvalError> {
        let base = self.enter_closure(c, args.len())?;
        for (i, a) in args.iter().enumerate() {
            self.regs[base + i] = a.clone();
        }
        self.finish_closure(c, base)
    }

    #[inline]
    pub(crate) fn call_closure_1(&mut self, c: &Closure, a0: Value) -> Result<Value, EvalError> {
        let base = self.enter_closure(c, 1)?;
        self.regs[base] = a0;
        self.finish_closure(c, base)
    }

    #[inline]
    pub(crate) fn call_closure_2(&mut self, c: &Closure, a0: Value, a1: Value) -> Result<Value, EvalError> {
        let base = self.enter_closure(c, 2)?;
        self.regs[base] = a0;
        self.regs[base + 1] = a1;
        self.finish_closure(c, base)
    }

    fn call_closure_from_regs(&mut self, c: &Closure, arg_base: usize, argc: usize) -> Result<Value, EvalError> {
        let base = self.enter_closure(c, argc)?;
        for i in 0..argc {
            self.regs[base + i] = std::mem::replace(&mut self.regs[arg_base + i], Value::Bool(false));
        }
        self.finish_closure(c, base)
    }

    fn resolve_token(&self, name: &str) -> Result<Value, EvalError> {
        let leaf = self
            .tokens
            .and_then(|t| t.get(name).copied())
            .ok_or_else(|| EvalError::Type(format!("nothing provides @{name}")))?;
        (self.read)(leaf).ok_or(EvalError::Unresolved(leaf))
    }

    fn make_closure(&mut self, program: &Arc<Program>, func: u16, captures: &[Value], base: usize) -> Result<Value, EvalError> {
        let proto = &program.funcs[func as usize];
        let mut cap_vals = Vec::with_capacity(proto.captures.len());
        for c in proto.captures.iter() {
            let v = match c.from {
                CaptureFrom::Local(r) => self.regs[base + r as usize].clone(),
                CaptureFrom::Capture(ci) => captures[ci as usize].clone(),
                CaptureFrom::Leaf(li) => {
                    let l = program.leaves[li as usize];
                    (self.read)(l).ok_or(EvalError::Unresolved(l))?
                }
                CaptureFrom::Token(ti) => self.resolve_token(&program.tokens[ti as usize])?,
            };
            cap_vals.push(v);
        }
        Ok(Value::Fn(Arc::new(Closure { program: program.clone(), func, captures: cap_vals.into() })))
    }

    fn exec_frame(&mut self, program: &Arc<Program>, func_idx: usize, captures: &[Value], base: usize) -> Result<Value, EvalError> {
        let code = &program.funcs[func_idx].code;
        let mut pc: usize = 0;
        loop {
            match code[pc] {
                Op::LoadConst { dst, idx } => self.regs[base + dst as usize] = program.consts[idx as usize].clone(),
                Op::LoadLeaf { dst, idx } => {
                    let l = program.leaves[idx as usize];
                    self.regs[base + dst as usize] = (self.read)(l).ok_or(EvalError::Unresolved(l))?;
                }
                Op::LoadToken { dst, idx } => self.regs[base + dst as usize] = self.resolve_token(&program.tokens[idx as usize])?,
                Op::LoadCap { dst, idx } => self.regs[base + dst as usize] = captures[idx as usize].clone(),
                Op::Move { dst, src } => self.regs[base + dst as usize] = self.regs[base + src as usize].clone(),
                Op::Neg { dst, src } => {
                    let out = match &self.regs[base + src as usize] {
                        Value::Number(n) => Value::Number(-n),
                        Value::Quantity { si, dim } => Value::Quantity { si: -si, dim: *dim },
                        Value::Series { data, dim } => {
                            let data = data.clone();
                            let dim = *dim;
                            self.charge(data.len())?;
                            Value::series(data.iter().map(|x| -x).collect::<Vec<_>>(), dim)
                        }
                        v => return Err(EvalError::Type(format!("cannot negate {}", v.kind().name()))),
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::Not { dst, src } => {
                    let out = match &self.regs[base + src as usize] {
                        Value::Bool(b) => Value::Bool(!b),
                        v => return Err(EvalError::Type(format!("cannot negate {}", v.kind().name()))),
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::Bin { op, dst, a, b } => {
                    let (ra, rb) = (base + a as usize, base + b as usize);
                    let out = match (&self.regs[ra], &self.regs[rb]) {
                        (Value::Number(x), Value::Number(y)) => match op {
                            BinOp::Add => Value::Number(x + y),
                            BinOp::Sub => Value::Number(x - y),
                            BinOp::Mul => Value::Number(x * y),
                            BinOp::Div => Value::Number(x / y),
                            BinOp::Mod => Value::Number(x % y),
                            BinOp::Lt => Value::Bool(x < y),
                            BinOp::Le => Value::Bool(x <= y),
                            BinOp::Gt => Value::Bool(x > y),
                            BinOp::Ge => Value::Bool(x >= y),
                            BinOp::Eq => Value::Bool(x == y),
                            BinOp::Ne => Value::Bool(x != y),
                            BinOp::And | BinOp::Or => return Err(EvalError::Type(format!("number {} number", op.symbol()))),
                        },
                        (Value::Bool(x), Value::Bool(y)) if matches!(op, BinOp::And | BinOp::Or) => {
                            Value::Bool(if op == BinOp::And { *x && *y } else { *x || *y })
                        }
                        _ => {
                            let (va, vb) = (self.regs[ra].clone(), self.regs[rb].clone());
                            crate::expr::binary_slow(op, &va, &vb, self)?
                        }
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::GetField { dst, src, field } => {
                    let out = read_field(&self.regs[base + src as usize], field)?;
                    self.regs[base + dst as usize] = out;
                }
                Op::GetCapField { dst, cap, field } => {
                    let out = read_field(&captures[cap as usize], field)?;
                    self.regs[base + dst as usize] = out;
                }
                Op::MakeRecord { dst, shape, base: arg_base } => {
                    let (ref rec_shape, ref order) = program.shapes[shape as usize];
                    let ab = base + arg_base as usize;
                    let mut vals = Vec::with_capacity(order.len());
                    for &src_i in order.iter() {
                        vals.push(std::mem::replace(&mut self.regs[ab + src_i as usize], Value::Bool(false)));
                    }
                    self.regs[base + dst as usize] = Value::record_with_shape(rec_shape.clone(), vals);
                }
                Op::MakeClosure { dst, func } => {
                    let c = self.make_closure(program, func, captures, base)?;
                    self.regs[base + dst as usize] = c;
                }
                Op::Try { dst, func, end } => {
                    let r = self.make_closure(program, func, captures, base).and_then(|c| match &c {
                        Value::Fn(c) => self.call_closure(c, &[]),
                        _ => unreachable!("make_closure makes a function"),
                    });
                    if let Ok(v) = r {
                        self.regs[base + dst as usize] = v;
                        pc = end as usize;
                        continue;
                    }
                }
                Op::Jump { target } => {
                    pc = target as usize;
                    continue;
                }
                Op::JumpIfFalse { cond, target } => match &self.regs[base + cond as usize] {
                    Value::Bool(true) => {}
                    Value::Bool(false) => {
                        pc = target as usize;
                        continue;
                    }
                    Value::Series { .. } => return Err(EvalError::Type("a condition over a series is not one bool; use where(cond, a, b) for each element".into())),
                    v => return Err(EvalError::Type(format!("condition is {}, not bool", v.kind().name()))),
                },
                Op::CallMath1 { func, dst, a } => {
                    let ra = base + a as usize;
                    let out = match &self.regs[ra] {
                        Value::Number(x) => Value::Number(apply_math1_f64(func, *x)),
                        _ => {
                            let va = self.regs[ra].clone();
                            call_math1_slow(func, &va, self)?
                        }
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::CallMath2 { func, dst, a, b } => {
                    let (ra, rb) = (base + a as usize, base + b as usize);
                    let out = match (&self.regs[ra], &self.regs[rb]) {
                        (Value::Number(x), Value::Number(y)) => Value::Number(apply_math2_f64(func, *x, *y)),
                        _ => {
                            let (va, vb) = (self.regs[ra].clone(), self.regs[rb].clone());
                            call_math2_slow(func, &va, &vb, self)?
                        }
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::CallBuiltin { func, dst, base: arg_base, argc } => {
                    let out = self.call_builtin(func, base + arg_base as usize, argc as usize)?;
                    self.regs[base + dst as usize] = out;
                }
                Op::CallCap { dst, cap, base: arg_base, argc } => {
                    let out = match &captures[cap as usize] {
                        Value::Fn(c) => self.call_closure_from_regs(c, base + arg_base as usize, argc as usize)?,
                        v => return Err(err_not_callable(v)),
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::Apply { dst, callee, base: arg_base, argc } => {
                    let f = self.regs[base + callee as usize].clone();
                    let out = match f {
                        Value::Fn(c) => self.call_closure_from_regs(&c, base + arg_base as usize, argc as usize)?,
                        v => return Err(err_not_callable(&v)),
                    };
                    self.regs[base + dst as usize] = out;
                }
                Op::UnknownFunc { idx } => return Err(EvalError::UnknownFunction(program.unknowns[idx as usize].to_string())),
                Op::UnboundVar { idx } => return Err(EvalError::Type(format!("{} is not defined here", program.unknowns[idx as usize]))),
                Op::Return { src } => return Ok(std::mem::replace(&mut self.regs[base + src as usize], Value::Bool(false))),
            }
            pc += 1;
        }
    }

    fn call_builtin(&mut self, func: FuncId, ab: usize, argc: usize) -> Result<Value, EvalError> {
        use FuncId::*;
        match func {
            Map | Filter | FlatMap | SortBy | MinBy | MaxBy | Any | All => {
                if argc != 2 {
                    return Err(EvalError::Arity { func: func.name().to_owned(), expected: 2, got: argc });
                }
                let (xs, f) = (self.regs[ab].clone(), self.regs[ab + 1].clone());
                return crate::list::call_hof(func, &xs, &f, self);
            }
            ArgMin | ArgMax if argc == 2 => {
                let (xs, f) = (self.regs[ab].clone(), self.regs[ab + 1].clone());
                return crate::list::call_hof(func, &xs, &f, self);
            }
            Find => {
                if !(2..=3).contains(&argc) {
                    return Err(EvalError::Arity { func: "find".to_owned(), expected: 2, got: argc });
                }
                let (xs, f) = (self.regs[ab].clone(), self.regs[ab + 1].clone());
                let fallback = (argc == 3).then(|| self.regs[ab + 2].clone());
                return crate::list::find_vm(&xs, &f, fallback.as_ref(), self);
            }
            Fold => {
                if argc != 3 {
                    return Err(EvalError::Arity { func: "fold".to_owned(), expected: 3, got: argc });
                }
                let (xs, init, f) = (self.regs[ab].clone(), self.regs[ab + 1].clone(), self.regs[ab + 2].clone());
                return crate::list::fold_vm(&xs, init, &f, self);
            }
            Sample => {
                if argc != 4 {
                    return Err(EvalError::Arity { func: "sample".to_owned(), expected: 4, got: argc });
                }
                let (f, a, b, n) = (self.regs[ab].clone(), self.regs[ab + 1].clone(), self.regs[ab + 2].clone(), self.regs[ab + 3].clone());
                return crate::series::sample_vm(&f, &a, &b, &n, self);
            }
            Minimize | Maximize => {
                if !(3..=4).contains(&argc) {
                    return Err(EvalError::Arity { func: func.name().to_owned(), expected: 3, got: argc });
                }
                let (f, lo, hi) = (self.regs[ab].clone(), self.regs[ab + 1].clone(), self.regs[ab + 2].clone());
                let samples = (argc == 4).then(|| self.regs[ab + 3].clone());
                return crate::series::optimize_vm(func == Maximize, &f, &lo, &hi, samples.as_ref(), self);
            }
            SolveRoot => {
                if argc != 3 {
                    return Err(EvalError::Arity { func: "solve_root".to_owned(), expected: 3, got: argc });
                }
                let (f, lo, hi) = (self.regs[ab].clone(), self.regs[ab + 1].clone(), self.regs[ab + 2].clone());
                return crate::series::solve_root_vm(&f, &lo, &hi, self);
            }
            Deref => {
                // Closures are strictly closed: never forward the caller's resolver
                // inside a closure frame, so cross-binding calls cannot bypass
                // reactive tracked-read registration (`graph.rs`).
                let closed = |_: Leaf| None;
                let read: &dyn Fn(Leaf) -> Option<Value> = if self.depth > 0 { &closed } else { self.read };
                return crate::expr::deref_vm(&self.regs[ab..ab + argc], read);
            }
            _ => {}
        }
        let (res, work_cost) = dispatch_pure(func, &self.regs[ab..ab + argc], self.work)?;
        if work_cost > 0 {
            self.charge(work_cost)?;
        }
        Ok(res)
    }
}

#[inline]
/// A field of a record, unless it is a program's output that is not here.
pub(crate) fn here(v: &Value) -> Result<Value, EvalError> {
    match v {
        Value::Away(a) => Err(EvalError::Type(a.to_string())),
        v => Ok(v.clone()),
    }
}
fn read_field(v: &Value, field: &'static str) -> Result<Value, EvalError> {
    match v {
        Value::Record { shape, vals } => match shape.index_interned(field) {
            Some(i) => here(&vals[i]),
            None => Err(err_missing_field(shape, field)),
        },
        other => Err(err_not_record(other, field)),
    }
}

#[cold]
#[inline(never)]
fn err_missing_field(shape: &RecordShape, field: &'static str) -> EvalError {
    EvalError::Type(format!("{} has no field {field:?}; fields: {}", shape.kind(), shape.keys().join(", ")))
}

#[cold]
#[inline(never)]
fn err_not_record(v: &Value, field: &'static str) -> EvalError {
    EvalError::Type(format!("cannot read field {field:?} of {}", v.kind().name()))
}

#[cold]
#[inline(never)]
fn err_not_callable(v: &Value) -> EvalError {
    EvalError::Type(format!("cannot call {}; only a function (x => …) can be called", v.kind().name()))
}

#[inline]
fn apply_math1_f64(func: Math1, x: f64) -> f64 {
    match func {
        Math1::Abs => x.abs(),
        Math1::Floor => x.floor(),
        Math1::Ceil => x.ceil(),
        Math1::Round => x.round(),
        Math1::Sin => x.sin(),
        Math1::Cos => x.cos(),
        Math1::Tan => x.tan(),
        Math1::Asin => x.asin(),
        Math1::Acos => x.acos(),
        Math1::Atan => x.atan(),
        Math1::Sqrt => x.sqrt(),
        Math1::Log10 => x.log10(),
        Math1::Ln => x.ln(),
        Math1::Exp => x.exp(),
        Math1::Sinc => if x == 0.0 { 1.0 } else { x.sin() / x },
    }
}

#[inline]
fn apply_math2_f64(func: Math2, x: f64, y: f64) -> f64 {
    match func {
        Math2::Min => x.min(y),
        Math2::Max => x.max(y),
        Math2::Atan2 => x.atan2(y),
        Math2::Pow => x.powf(y),
        Math2::Hypot => x.hypot(y),
    }
}

fn call_math1_slow(func: Math1, a: &Value, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    if let Value::Array(a) = a {
        return Err(EvalError::Type(crate::array::refused(func.name(), a)));
    }
    if matches!(a, Value::Series { .. }) {
        let (v, cost) = crate::series::broadcast_counted(func.name(), std::slice::from_ref(a), vm.work)?;
        if cost > 0 {
            vm.charge(cost)?;
        }
        return Ok(v);
    }
    crate::expr::floor_scalar_1(func, a)
}

fn call_math2_slow(func: Math2, a: &Value, b: &Value, vm: &mut Vm<'_>) -> Result<Value, EvalError> {
    if let (Value::Array(x), _) | (_, Value::Array(x)) = (a, b) {
        return Err(EvalError::Type(crate::array::refused(func.name(), x)));
    }
    if matches!(a, Value::Series { .. }) || matches!(b, Value::Series { .. }) {
        let args = [a.clone(), b.clone()];
        let (v, cost) = crate::series::broadcast_counted(func.name(), &args, vm.work)?;
        if cost > 0 {
            vm.charge(cost)?;
        }
        return Ok(v);
    }
    crate::expr::floor_scalar_2(func, a, b)
}

fn dispatch_pure(func: FuncId, args: &[Value], work_so_far: u64) -> Result<(Value, usize), EvalError> {
    if let Some(r) = crate::array::call(func, args, work_so_far) {
        return r;
    }
    if let Some(r) = crate::list::call_pure(func, args, work_so_far) {
        return r;
    }
    if let Some(r) = crate::series::call_pure(func, args, work_so_far) {
        return r;
    }
    Ok((crate::expr::call_scalar_or_text(func, args)?, 0))
}

/// Evaluate a pre-compiled `Program` with optional `@token` bindings.
pub fn eval_program(
    program: &Arc<Program>,
    read: &dyn Fn(Leaf) -> Option<Value>,
    tokens: Option<&BTreeMap<String, Leaf>>,
) -> Result<Value, EvalError> {
    eval_program_counted(program, read, tokens).map(|(v, _)| v)
}

/// Evaluate a pre-compiled `Program`, also returning the work units consumed.
pub fn eval_program_counted(
    program: &Arc<Program>,
    read: &dyn Fn(Leaf) -> Option<Value>,
    tokens: Option<&BTreeMap<String, Leaf>>,
) -> Result<(Value, u64), EvalError> {
    let mut vm = Vm::new(read, tokens);
    let num_regs = program.funcs[0].num_regs as usize;
    vm.regs.resize(num_regs, Value::Bool(false));
    let res = vm.exec_frame(program, 0, &[], 0)?;
    Ok((res, vm.work()))
}

/// Compile and evaluate an expression once (for tests and one-off callers).
pub fn eval_expr(expr: &Expr, read: &dyn Fn(Leaf) -> Option<Value>) -> Result<Value, EvalError> {
    if let Some(r) = eval_trivial(expr, read, None) {
        return r;
    }
    let prog = Arc::new(compile(expr)?);
    eval_program(&prog, read, None)
}

#[inline]
fn eval_trivial(
    expr: &Expr,
    read: &dyn Fn(Leaf) -> Option<Value>,
    tokens: Option<&BTreeMap<String, Leaf>>,
) -> Option<Result<Value, EvalError>> {
    Some(match expr {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Const(c) => Ok(Value::Number(c.value())),
        Expr::Ref(l) => read(*l).ok_or(EvalError::Unresolved(*l)),
        Expr::Token(name) => match tokens.and_then(|t| t.get(name.as_str()).copied()) {
            Some(l) => read(l).ok_or(EvalError::Unresolved(l)),
            None => Err(EvalError::Type(format!("nothing provides @{name}"))),
        },
        _ => return None,
    })
}

fn has_lambda(expr: &Expr) -> bool {
    let mut found = false;
    expr.walk(&mut |e| found |= matches!(e, Expr::Lambda(..)));
    found
}

/// Per-cell lazy bytecode cache: trivial leaves/literals evaluate directly
/// with zero heap allocation, and non-trivial formulas cache their compiled
/// [`Program`] on their third evaluation (or immediately if they contain a
/// lambda), keeping one-shot and two-pass placement bindings at zero retained memory.
#[derive(Debug, Default)]
pub(crate) struct EvalCache {
    compiled: OnceLock<Arc<Program>>,
    hits: AtomicU8,
}

impl Clone for EvalCache {
    fn clone(&self) -> Self {
        let compiled = OnceLock::new();
        if let Some(p) = self.compiled.get() {
            let _ = compiled.set(p.clone());
        }
        EvalCache { compiled, hits: AtomicU8::new(self.hits.load(Ordering::Relaxed)) }
    }
}

impl EvalCache {
    pub(crate) fn new() -> EvalCache {
        EvalCache::default()
    }

    pub(crate) fn eval(
        &self,
        expr: &Expr,
        read: &dyn Fn(Leaf) -> Option<Value>,
        tokens: Option<&BTreeMap<String, Leaf>>,
    ) -> Result<Value, EvalError> {
        if let Some(r) = eval_trivial(expr, read, tokens) {
            return r;
        }
        if let Some(prog) = self.compiled.get() {
            return eval_program(prog, read, tokens);
        }
        let prog = Arc::new(compile(expr)?);
        let h = self.hits.load(Ordering::Relaxed);
        if h >= 2 || has_lambda(expr) {
            let _ = self.compiled.set(prog.clone());
        } else {
            self.hits.store(h + 1, Ordering::Relaxed);
        }
        eval_program(&prog, read, tokens)
    }
}
