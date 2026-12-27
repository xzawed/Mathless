//! Typecheck + lowering AST → typed IR (W3).
//!
//! Rules for the MVP subset:
//! - arithmetic (`+ - * / %`): both operands the same numeric type (`f64`→`f64`, `i32`→`i32`);
//!   no implicit i32/f64 mixing. `%` is i32-only (SPEC-i32-division DP-D4). i32 `/` and `%`
//!   are TOTAL — the zero and `i32::MIN / -1` cases are closed in codegen, not here.
//! - ordered comparison (`< > <= >=`): both operands the same numeric type → `bool`
//! - equality (`== !=`): operands of equal type → `bool`
//! - `if` condition must be `bool`
//! - `return <e>`: type of `<e>` must equal the function's return type
//! - variables must be in scope (parameters and `let` locals)
//! - assignment (`x = e`) targets a `let mut` local only: parameters (D16 borrow) and
//!   immutable `let`s are rejected, and the RHS type must equal the variable's

use std::collections::{HashMap, HashSet};

use crate::ast::{self, BinOp, Expr, Stmt, Type};
use crate::ir::*;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct TypeError {
    pub message: String,
}

impl TypeError {
    pub fn new(message: impl Into<String>) -> Self {
        TypeError {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "type error: {}", self.message)
    }
}

impl std::error::Error for TypeError {}

/// How a name in scope was bound. Only [`Binding::LetMut`] may be assigned to; the other two
/// are rejected with a message that says *why* (DP-M2 — a parameter is a borrow for the
/// duration of the call, D16, so it is not a mutable slot either).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Binding {
    Param,
    /// An `out` parameter: assignable, but NOT readable (DP-O4). The host may have handed us
    /// the address of an uninitialised variable, so reading it is a mistake the language can
    /// prevent rather than document.
    OutParam,
    Let,
    LetMut,
    /// Received by `let (…) = f(…)`, where there is no place for a `mut`: a refusal must not
    /// recommend `let mut` for the same name (SPEC-lists-among-results §2.5).
    Received,
    /// The variable of a `for`: a local that no declaration can make assignable, so a refusal
    /// must not recommend `let mut` (SPEC-for-range DP-J4).
    Loop,
}

type Scope = HashMap<String, (IrType, Binding)>;

/// The built-in rounding functions (SPEC-rounding). All `f64 -> f64`, all matching C's
/// `<math.h>` exactly — signed zero, NaN and infinities included (DP-R3).
///
/// They exist because `f64::floor` and friends are **not in `core`**, so a module that needs
/// to round had only `(x) as i32 as f64`, which saturates at `i32::MAX` and silently returns
/// 2,147,483,647 for any larger amount (measured).
///
/// **An enum, not `&[&str]`, and that is the whole point.** It was a string list, and the
/// emitter that turns a name into a Rust body matched on `&str` with a `_ => {}` tail — so
/// adding a fifth name made the frontend accept the call while codegen emitted nothing for
/// it. Measured: adding `"sqrt"` to the list made `export fn f(x: f64) -> f64 { return
/// sqrt(x) }` pass the frontend and emit `ml_sqrt(x)` with no `fn ml_sqrt` anywhere — a
/// generated crate calling a function it does not define, which is exactly the defect #158
/// fixed in a different helper family.
///
/// A `&str` match is a decision the compiler cannot check. An enum is one it must: measured
/// after this change, adding a fifth variant fails to build with `error[E0004]:
/// non-exhaustive patterns: `Rounder::Sqrt` not covered` at both the emitter and `name()`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Rounder {
    Floor,
    Ceil,
    Round,
    Trunc,
}

impl Rounder {
    /// Every rounder, in the order a diagnostic should list them.
    ///
    /// A list, so it can drift from the enum — but only in the harmless direction. Dropping a
    /// variant from here loses it from a message; ADDING a variant to the enum is caught by
    /// the exhaustive matches in [`Rounder::name`] and `emit_rounding_helpers`, which is the
    /// direction that shipped a broken module.
    pub const ALL: &'static [Rounder] = &[
        Rounder::Floor,
        Rounder::Ceil,
        Rounder::Round,
        Rounder::Trunc,
    ];

    /// The surface name a user calls. Exhaustive on purpose.
    pub fn name(self) -> &'static str {
        match self {
            Rounder::Floor => "floor",
            Rounder::Ceil => "ceil",
            Rounder::Round => "round",
            Rounder::Trunc => "trunc",
        }
    }

    /// The rounder a call names, if it names one.
    pub fn from_name(name: &str) -> Option<Rounder> {
        Rounder::ALL.iter().copied().find(|r| r.name() == name)
    }
}

/// `len(xs)` — the one builtin that takes an array (SPEC-array-input 2.5).
///
/// A NAME, not a keyword: `let len = 3` stays legal, exactly as DP-R1 decided for the
/// rounding builtins. What it costs is that a user FUNCTION may not be called this either,
/// which is checked beside theirs.
pub const LEN_BUILTIN: &str = "len";

/// The string length builtin — **bytes, NUL excluded** (`SPEC-string-length`, DP-L1).
///
/// Deliberately NOT `len`, and that name is the design rather than a preference. Bytes are
/// not characters (DP-L2), which is this slice's only new risk, and **the name is the only
/// defence the compiler can see** — everything else is a comment, and `SPEC-array-return`
/// §5.2-1 already records that comments are not enforced.
///
/// The repository has made the other trade once: `ml_cap` counts BYTES for a string return
/// and ELEMENTS for an array return, and that SPEC's §2.2 describes the resulting overrun as
/// possibly silent. Doing it a second time to save one name was the lighter side of the
/// scale (DP-L4, reversed before implementation).
pub const BYTE_LEN_BUILTIN: &str = "byte_len";

/// `byte_slice(s, from, to)` — the half-open span of a borrowed string (`SPEC-string-slice`).
pub const BYTE_SLICE_BUILTIN: &str = "byte_slice";

/// `fixed(x, places)` — fixed-point decimal text (`SPEC-fixed-decimals`).
pub const FIXED_BUILTIN: &str = "fixed";

/// `grouped(x, places)` — what `fixed` writes, with a `,` before every third integer digit
/// (`SPEC-grouped-numbers`). It takes an f64 only, as `fixed` does (DP-G5).
pub const GROUPED_BUILTIN: &str = "grouped";

/// `min(a, b)` and `max(a, b)` (`SPEC-else-min-max` §2.3).
pub const MIN_BUILTIN: &str = "min";
pub const MAX_BUILTIN: &str = "max";

/// `push(xs, v)`, the one built-in that is a statement (`SPEC-growing-lists` §2.1). Like `min` it
/// may be declared by the module, and then the module's own is the one called.
pub const PUSH_BUILTIN: &str = "push";

/// `positions_desc(xs, …)` and `positions_asc(xs, …)` (`SPEC-sorted-positions`), which the module
/// may declare as well. The word says what is given: a position and an i32 element have one type,
/// so nothing but the name can tell an author which it is (DP-SP2).
pub const POSITIONS_DESC_BUILTIN: &str = "positions_desc";
pub const POSITIONS_ASC_BUILTIN: &str = "positions_asc";

/// The most decimal places `fixed` will produce. An f64 carries about 15–16 significant
/// digits, so a tenth place is past what the value can justify — and this slice exists
/// because silently producing digits nobody can trust is the defect it closes.
pub const FIXED_MAX_PLACES: i32 = 9;

/// The name that means "the array this function returns" (SPEC-array-return DP-R7).
///
/// **Not a keyword.** It follows `len` rather than `if`: the name only means the return buffer
/// inside a function declared `-> [T]!`, so `let result = 0` stays legal everywhere else and
/// no existing program breaks. The cost is that inside such a function the name is taken, and
/// declaring a local called `result` there is refused with a message that says to rename it.
pub const RESULT: &str = "result";

pub fn check(module: &ast::Module) -> Result<IrModule, TypeError> {
    // SPEC-constants DP-K5: every constant becomes its literal BEFORE anything is checked, so
    // each check below sees exactly what it would have seen had the author written the
    // literal — `x / ZERO` meets the literal-zero rule on the AST, `xs[NEG]` meets the
    // negative-index rule on the IR. Folding in only one of those layers would leave the
    // other open to a named constant.
    let (folded, consts) = fold_constants(module)?;
    let module = &folded;
    // Module-scoped error table (D17). Codes are positive i32 (parser-validated).
    let mut error_table: Scope2 = HashMap::new();
    let mut errors = Vec::with_capacity(module.errors.len());
    // Two names may not share a VALUE either (SPEC-fallible-calls DP-F9). The header emits a
    // `#define ML_ERR_<NAME>` per declaration, so a collision gives the host two constants
    // with one value: its `if (st == ML_ERR_A) … else if (st == ML_ERR_B)` always takes the
    // first branch, and two distinct module failures collapse into one.
    //
    // This was survivable while a code never crossed a function boundary — whoever wrote the
    // codes also read them. `try` propagation ends that: a code now arrives from a helper the
    // host has never seen, and the host has nothing but the number.
    let mut by_code: HashMap<i32, String> = HashMap::new();
    // lowercased name -> the spelling it was first declared with.
    let mut by_name: HashMap<String, String> = HashMap::new();
    for e in &module.errors {
        if let Some(first) = by_code.get(&e.code) {
            return Err(TypeError::new(format!(
                "error '{}' and error '{first}' both use code {} — a host maps a status to a \
                 name by its value, so two names with one value are indistinguishable at the \
                 boundary. Give them different codes",
                e.name, e.code
            )));
        }
        by_code.insert(e.code, e.name.clone());
        // Case-insensitively, for the same reason function names (below) and parameter names
        // (`check_fn`) are: the name is emitted verbatim as a constant in the generated Delphi
        // unit, and Pascal does not distinguish case. Measured before this check, `error E_Neg
        // = 1` + `error E_NEG = 2` compiled and put both `ML_M_ERR_E_Neg = 1;` and
        // `ML_M_ERR_E_NEG = 2;` into one `.pas` — the same identifier, declared twice.
        if let Some(first) = by_name.insert(e.name.to_ascii_lowercase(), e.name.clone()) {
            return Err(TypeError::new(format!(
                "duplicate error '{}' — it collides with '{first}'. Error names must be unique \
                 case-insensitively, because each becomes a constant in the generated Delphi \
                 unit and Pascal does not distinguish case",
                e.name
            )));
        }
        error_table.insert(e.name.clone(), e.code);
        errors.push(IrErrorDecl {
            name: e.name.clone(),
            code: e.code,
        });
    }
    // Function names must be unique case-insensitively. Same-case duplicates collide as
    // duplicate `#[no_mangle] mlx_<name>` symbols at link time; `foo` vs `Foo` are distinct
    // in C/Rust but collide in the (case-insensitive) Delphi import unit.
    let mut seen_fns: HashSet<String> = HashSet::new();
    let mut functions = Vec::with_capacity(module.functions.len());
    for f in &module.functions {
        if !seen_fns.insert(f.name.to_ascii_lowercase()) {
            return Err(TypeError::new(format!(
                "duplicate function '{}' — function names must be unique case-insensitively (Delphi binding)",
                f.name
            )));
        }
        check_results_declaration(f)?;
        // Nothing is asked of the NAME of a function beyond that. Every function is emitted
        // behind a prefix of the compiler's (`ml_fn_`, `mlx_`, `ml_ck_`, `ml_st_`), so
        // `fn match` and `fn ml_floor` collide with nothing (SPEC-export-wrappers DP-W4). The
        // checks stay in force for PARAMETERS and LOCALS, which are emitted raw.
        functions.push(f);
    }

    // First pass: every signature, so calls resolve regardless of declaration order (DP-C4).
    let mut sigs: Sigs = HashMap::new();
    // Builtins go in first, so a user function of the same name collides below rather than
    // silently shadowing one. DP-R1: these are signatures, NOT lexer keywords — `let round = 1`
    // stays legal, because calls and variables are separate namespaces.
    for r in Rounder::ALL {
        sigs.insert(
            r.name().to_string(),
            Sig {
                params: vec![IrType::F64],
                ret: IrType::F64,
                fallible: false,
                exported: false,
                results: Vec::new(),
                outs: Vec::new(),
            },
        );
    }
    for f in &module.functions {
        // `len` is a builtin SIGNATURE too (DP-A4), so it is reserved for the same reason and
        // with the same wording. It is not in `Rounder` because it is polymorphic in the
        // element type and returns i32, which that enum's one shape cannot say.
        if f.name == LEN_BUILTIN {
            return Err(TypeError::new(format!(
                "function '{}' collides with the built-in `{LEN_BUILTIN}` — rename it \
                 (`{LEN_BUILTIN}(xs)` reads an array parameter's length and returns i32)",
                f.name
            )));
        }
        // Same rule for the string one, and it was missed on the first pass: `byte_len` was
        // added as a builtin and NOT added here, so `export fn byte_len(x: i32)` compiled
        // and shadowed it. Measured before the slice was finished (SPEC §3.1).
        if f.name == BYTE_LEN_BUILTIN {
            return Err(TypeError::new(format!(
                "function '{}' collides with the built-in `{BYTE_LEN_BUILTIN}` — rename it \
                 (`{BYTE_LEN_BUILTIN}(s)` counts a string's bytes up to the NUL and returns \
                 i32)",
                f.name
            )));
        }
        if f.name == FIXED_BUILTIN {
            return Err(TypeError::new(format!(
                "function '{}' collides with the built-in `{FIXED_BUILTIN}` — rename it \
                 (`{FIXED_BUILTIN}(x, places)` renders an f64 as fixed-point decimal text)",
                f.name
            )));
        }
        if f.name == GROUPED_BUILTIN {
            return Err(TypeError::new(format!(
                "function '{}' collides with the built-in `{GROUPED_BUILTIN}` — rename it \
                 (`{GROUPED_BUILTIN}(x, places)` renders an f64 with thousands separators)",
                f.name
            )));
        }
        // …and the third one, added at the same time as the builtin rather than after review
        // found it missing. That omission is one slice old (`byte_len`, above).
        if f.name == BYTE_SLICE_BUILTIN {
            return Err(TypeError::new(format!(
                "function '{}' collides with the built-in `{BYTE_SLICE_BUILTIN}` — rename it \
                 (`{BYTE_SLICE_BUILTIN}(s, from, to)` returns the half-open byte span \
                 `[from, to)` of a string)",
                f.name
            )));
        }
        if Rounder::from_name(&f.name).is_some() {
            return Err(TypeError::new(format!(
                "function '{}' collides with the built-in `{}` — rename it (the built-ins are \
                 {}, all f64 -> f64)",
                f.name,
                f.name,
                Rounder::ALL
                    .iter()
                    .map(|r| r.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        sigs.insert(f.name.clone(), signature(f));
    }
    // Before checking bodies: the call graph must be acyclic (DP-C2).
    reject_recursion(module)?;

    let mut checked = Vec::with_capacity(functions.len());
    for f in functions {
        checked.push(check_function(f, &error_table, &sigs)?);
    }
    Ok(IrModule {
        functions: checked,
        errors,
        consts,
    })
}

/// Validate the constant declarations and fold every use into its literal (SPEC-constants).
///
/// Returns the module with no constant left in any body, plus the `export const`s for the
/// bindings and the fingerprint. A plain `const` leaves no trace after this: it is body, so
/// changing it ships by replacing the file (DP-K1).
fn fold_constants(module: &ast::Module) -> Result<(ast::Module, Vec<IrConstDecl>), TypeError> {
    let mut literal: HashMap<&str, Expr> = HashMap::new();
    let mut by_name: HashMap<String, &str> = HashMap::new();
    let errors: HashMap<String, &str> = module
        .errors
        .iter()
        .map(|e| (e.name.to_ascii_lowercase(), e.name.as_str()))
        .collect();
    let mut exported = Vec::new();
    for c in &module.consts {
        let name = c.name.as_str();
        // In an array-returning function `result` is the host's buffer, so a constant of
        // that name would mean two things in one body.
        if name == RESULT {
            return Err(TypeError::new(format!(
                "a constant cannot be named `{RESULT}` — in a function that returns an array, \
                 that name is the host's output buffer"
            )));
        }
        let lower = name.to_ascii_lowercase();
        // Case-insensitively, for the reason error names are: an exported one is a constant
        // in the generated Delphi unit, and Pascal does not distinguish case.
        if let Some(first) = by_name.insert(lower.clone(), name) {
            return Err(TypeError::new(format!(
                "duplicate constant '{name}' — it collides with '{first}'. Constant names must \
                 be unique case-insensitively, because an exported one becomes a constant in \
                 the generated Delphi unit and Pascal does not distinguish case"
            )));
        }
        if let Some(err) = errors.get(&lower) {
            return Err(TypeError::new(format!(
                "constant '{name}' has the name of error '{err}' — one name, one meaning \
                 (SPEC-constants DP-K6). Rename one"
            )));
        }
        let (expr, i32_value) = match c.value {
            ast::ConstValue::Int(v) => {
                let Ok(v) = i32::try_from(v) else {
                    return Err(TypeError::new(format!(
                        "constant '{name}' = {v} does not fit in i32 ({}..={})",
                        i32::MIN,
                        i32::MAX
                    )));
                };
                (Expr::Int(i64::from(v)), Some(v))
            }
            ast::ConstValue::Float(x) => (Expr::Number(x), None),
            ast::ConstValue::Bool(b) => (Expr::Bool(b), None),
        };
        if c.exported {
            let Some(value) = i32_value else {
                return Err(TypeError::new(format!(
                    "export const '{name}' must be an i32 — an exported constant becomes a C \
                     `#define` and a Pascal `const`, and i32 is the type both carry exactly. \
                     A plain `const` may be f64 or bool (SPEC-constants DP-K2)"
                )));
            };
            exported.push(IrConstDecl {
                name: c.name.clone(),
                value,
            });
        }
        literal.insert(name, expr);
    }

    let mut folded = module.clone();
    if literal.is_empty() {
        return Ok((folded, exported));
    }
    for f in &mut folded.functions {
        for p in &f.params {
            if literal.contains_key(p.name.as_str()) {
                return Err(TypeError::new(format!(
                    "function '{}': parameter '{}' hides the constant of the same name — a name \
                     that could mean two values is refused (SPEC-constants DP-K6). Rename it",
                    f.name, p.name
                )));
            }
        }
        fold_block(&mut f.body, &literal, &f.name)?;
    }
    Ok((folded, exported))
}

fn fold_block(
    body: &mut [Stmt],
    literal: &HashMap<&str, Expr>,
    fname: &str,
) -> Result<(), TypeError> {
    let hides = |name: &str| -> Result<(), TypeError> {
        if literal.contains_key(name) {
            return Err(TypeError::new(format!(
                "function '{fname}': local '{name}' hides the constant of the same name — a \
                 name that could mean two values is refused (SPEC-constants DP-K6). Rename it"
            )));
        }
        Ok(())
    };
    let assigns = |name: &str| -> Result<(), TypeError> {
        if literal.contains_key(name) {
            return Err(TypeError::new(format!(
                "function '{fname}': '{name}' is a constant and cannot be assigned — use \
                 `let mut` for a value that changes"
            )));
        }
        Ok(())
    };
    for s in body {
        match s {
            Stmt::If { cond, body, other } => {
                fold_expr(cond, literal);
                fold_block(body, literal, fname)?;
                fold_block(other, literal, fname)?;
            }
            Stmt::While { cond, body } => {
                fold_expr(cond, literal);
                fold_block(body, literal, fname)?;
            }
            Stmt::For {
                var,
                from,
                to,
                body,
            } => {
                hides(var)?;
                fold_expr(from, literal);
                fold_expr(to, literal);
                fold_block(body, literal, fname)?;
            }
            Stmt::Return(e) | Stmt::ResultLen(e) => fold_expr(e, literal),
            Stmt::Fail(_) | Stmt::ReturnNothing | Stmt::Break => {}
            Stmt::Let { name, value, .. } => {
                hides(name)?;
                fold_expr(value, literal);
            }
            Stmt::Assign { name, value } => {
                assigns(name)?;
                fold_expr(value, literal);
            }
            Stmt::ResultSet { index, value } => {
                fold_expr(index, literal);
                fold_expr(value, literal);
            }
            Stmt::SetElem { name, index, value } => {
                assigns(name)?;
                fold_expr(index, literal);
                fold_expr(value, literal);
            }
            Stmt::TryCall { dest, args, .. } => {
                match dest {
                    ast::TryDest::Let { name, .. } => hides(name)?,
                    ast::TryDest::Assign(name) => assigns(name)?,
                    ast::TryDest::Return | ast::TryDest::Nothing => {}
                }
                for a in args {
                    fold_expr(a, literal);
                }
            }
            Stmt::Call { args, .. } => {
                for a in args {
                    fold_expr(a, literal);
                }
            }
            Stmt::LetMany { names, args, .. } => {
                for name in names.iter().flatten() {
                    hides(name)?;
                }
                for a in args {
                    fold_expr(a, literal);
                }
            }
            Stmt::ReturnMany(values) => {
                for v in values {
                    fold_expr(v, literal);
                }
            }
        }
    }
    Ok(())
}

/// Replace every constant reference with its literal. Only `Var` can name a constant: calls
/// and array bases are other namespaces, and a local of the same name was refused above.
fn fold_expr(e: &mut Expr, literal: &HashMap<&str, Expr>) {
    match e {
        Expr::Var(name) => {
            if let Some(lit) = literal.get(name.as_str()) {
                *e = lit.clone();
            }
        }
        Expr::Number(_) | Expr::Str(_) | Expr::Int(_) | Expr::Bool(_) => {}
        Expr::Call { args, .. } | Expr::TryCall { args, .. } => {
            for a in args {
                fold_expr(a, literal);
            }
        }
        Expr::Unary { operand, .. } | Expr::Cast { operand, .. } => fold_expr(operand, literal),
        Expr::Binary { lhs, rhs, .. } => {
            fold_expr(lhs, literal);
            fold_expr(rhs, literal);
        }
        Expr::If { cond, then, other } => {
            for part in [cond, then, other] {
                fold_expr(part, literal);
            }
        }
        Expr::Index { index, .. } => fold_expr(index, literal),
        Expr::NewList { value, length } => {
            fold_expr(value, literal);
            fold_expr(length, literal);
        }
        Expr::Part { from, to, .. } => {
            fold_expr(from, literal);
            fold_expr(to, literal);
        }
    }
}

/// Error-code name → resolved positive code.
type Scope2 = HashMap<String, i32>;

/// A callable function's shape, gathered in a first pass so declaration order does not
/// matter (DP-C4).
struct Sig {
    /// What a call writes between its parentheses — an `out` parameter is not among them.
    params: Vec<IrType>,
    ret: IrType,
    fallible: bool,
    /// Its declaration is what the host sees, so a message does not ask for another one.
    exported: bool,
    /// What `let (…) = f(…)` receives, in order (SPEC-several-results §2.2). Empty when the
    /// function has one result; otherwise two or more, and only the return value of an export
    /// with `out` parameters has no name.
    results: Vec<(Option<String>, IrType)>,
    /// The `out` parameters: position in the declaration, and type.
    outs: Vec<(usize, IrType)>,
}

type Sigs = HashMap<String, Sig>;

fn signature(f: &ast::Function) -> Sig {
    let outs = || f.params.iter().enumerate().filter(|(_, p)| p.out);
    let results = match f.ret {
        Type::Several => f
            .results
            .iter()
            .map(|r| (Some(r.name.clone()), ir_type(r.ty)))
            .collect(),
        // Neither is received beside another: a text is a piece of a `return`, and a list comes
        // alone.
        Type::Str | Type::Array(_) => Vec::new(),
        Type::Nothing => Vec::new(),
        Type::F64 | Type::Bool | Type::I32 if outs().next().is_none() => Vec::new(),
        Type::F64 | Type::Bool | Type::I32 => std::iter::once((None, ir_type(f.ret)))
            .chain(outs().map(|(_, p)| (Some(p.name.clone()), ir_type(p.ty))))
            .collect(),
    };
    Sig {
        params: f
            .params
            .iter()
            .filter(|p| !p.out)
            .map(|p| ir_type(p.ty))
            .collect(),
        ret: ir_type(f.ret),
        fallible: f.fallible,
        exported: f.exported,
        results,
        outs: outs().map(|(i, p)| (i, ir_type(p.ty))).collect(),
    }
}

/// The return type of `fname` as its author wrote it, without the `!`.
fn spelled(fname: &str, sigs: &Sigs) -> String {
    let sig = &sigs[fname];
    if sig.ret != IrType::Several {
        return sig.ret.to_string();
    }
    let each: Vec<String> = sig
        .results
        .iter()
        .map(|(name, ty)| format!("{}: {ty}", name.as_deref().unwrap_or("_")))
        .collect();
    format!("({})", each.join(", "))
}

/// `(goods, ship)`, for a message.
fn result_names(sig: &Sig) -> String {
    let each: Vec<&str> = sig
        .results
        .iter()
        .map(|(name, _)| name.as_deref().unwrap_or("the return value"))
        .collect();
    format!("({})", each.join(", "))
}

/// `let (goods, ship) = try priced(…)`, or `let value = try price(…)` — the form that receives
/// what `callee` returns, with names that can be used where the message is read: a declared name
/// that is taken here, or that no local may have, gets a number.
fn receiving_form(callee: &str, scope: &Scope, fname: &str, sigs: &Sigs) -> String {
    let (sig, own) = (&sigs[callee], &sigs[fname]);
    let usable = |n: &str| check_local_name(n, scope, own.ret, fname, own.fallible).is_ok();
    let declared: Vec<Option<&str>> = if sig.results.is_empty() {
        vec![None]
    } else {
        sig.results.iter().map(|(n, _)| n.as_deref()).collect()
    };
    let mut taken: Vec<String> = sig.results.iter().filter_map(|(n, _)| n.clone()).collect();
    let mut names = Vec::with_capacity(declared.len());
    for declared in declared {
        if let Some(name) = declared.filter(|n| usable(n)) {
            names.push(name.to_string());
            continue;
        }
        let base = declared.unwrap_or("value");
        let mut n = 1;
        let name = loop {
            // A prefix the compiler owns stays refused whatever number follows it.
            let stem = if n < 10 { base } else { "value" };
            let candidate = if n == 1 {
                stem.to_string()
            } else {
                format!("{stem}{n}")
            };
            if usable(&candidate) && !taken.contains(&candidate) {
                break candidate;
            }
            n += 1;
        };
        taken.push(name.clone());
        names.push(name);
    }
    let marker = if sig.fallible { "try " } else { "" };
    let names = match names.as_slice() {
        [one] => one.clone(),
        several => format!("({})", several.join(", ")),
    };
    format!("let {names} = {marker}{callee}(…)")
}

/// A call to a function with several results, where one value belongs.
fn not_one_value(callee: &str, scope: &Scope, fname: &str, sigs: &Sigs) -> TypeError {
    let sig = &sigs[callee];
    TypeError::new(format!(
        "function '{fname}': '{callee}' has {} results {}, so a call to it is not a value. \
         Receive them in a `let` of their own, with `_` for one you do not use: `{}`",
        sig.results.len(),
        result_names(sig),
        receiving_form(callee, scope, fname, sigs)
    ))
}

/// What `-> (…)` may say (SPEC-several-results §2.1). The parser has already asked for two or
/// more, each with a name.
fn check_results_declaration(f: &ast::Function) -> Result<(), TypeError> {
    if f.exported && f.ret == Type::Several {
        // An `out` is a number or a bool, so an array or a string has to be what is returned.
        let filled = |ty: Type| match ty {
            Type::Array(_) | Type::Str => true,
            Type::F64 | Type::Bool | Type::I32 | Type::Several | Type::Nothing => false,
        };
        let large = f.results.iter().filter(|r| filled(r.ty)).count();
        if large > 1 {
            return Err(TypeError::new(format!(
                "function '{}' is an `export fn`, and one call gives a host one array or one \
                 string. Leave the computation in an internal function with these results, and \
                 give each of them an `export fn` of its own that receives them and returns the \
                 one",
                f.name
            )));
        }
        let back = f.results.iter().position(|r| filled(r.ty)).unwrap_or(0);
        let outs: Vec<String> = f
            .results
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != back)
            .map(|(_, r)| format!("out {}: {}", r.name, ir_type(r.ty)))
            .collect();
        return Err(TypeError::new(format!(
            "function '{}' is an `export fn`, and a host receives several values through `out` \
             parameters, not as several results: `export fn {}(…, {}) -> {}{}`",
            f.name,
            f.name,
            outs.join(", "),
            ir_type(f.results[back].ty),
            if f.fallible || large > 0 { "!" } else { "" }
        )));
    }
    for (i, r) in f.results.iter().enumerate() {
        if r.name == "_" {
            return Err(TypeError::new(format!(
                "function '{}': a result needs a name that says what it is, and `_` does not. \
                 `_` belongs where a result is received and not used",
                f.name
            )));
        }
        if f.results[..i].iter().any(|earlier| earlier.name == r.name) {
            return Err(TypeError::new(format!(
                "function '{}': '{}' names two of its results — a name used twice says nothing \
                 about which is which",
                f.name, r.name
            )));
        }
        return Err(match r.ty {
            Type::F64 | Type::Bool | Type::I32 => continue,
            Type::Several | Type::Nothing => {
                unreachable!("the parser reads one value's type after the name of a result")
            }
            Type::Array(_) if f.fallible => continue,
            Type::Array(_) => {
                let each: Vec<String> = f
                    .results
                    .iter()
                    .map(|r| format!("{}: {}", r.name, ir_type(r.ty)))
                    .collect();
                TypeError::new(format!(
                    "function '{}': result '{}' is an array, so the function must be declared \
                     `-> ({})!` -- there may be no memory for the list it gives, and `!` is how \
                     the surface says the status must be checked",
                    f.name,
                    r.name,
                    each.join(", ")
                ))
            }
            Type::Str => TypeError::new(format!(
                "function '{}': result '{}' is a string, and a string is returned alone — it is \
                 not a value but a piece of the text that goes into the host's buffer. Give it a \
                 function of its own, `fn … -> string`; the results of a function are i32, f64, \
                 bool, or an array of one of these",
                f.name, r.name
            )),
        });
    }
    Ok(())
}

/// Every function name called anywhere in `body`, in encounter order.
fn collect_calls(body: &[Stmt], out: &mut Vec<String>) {
    fn expr(e: &Expr, out: &mut Vec<String>) {
        match e {
            // A text call is an edge like any other: a cycle through one would overflow the
            // host's stack too.
            Expr::Call { name, args } | Expr::TryCall { name, args } => {
                out.push(name.clone());
                for a in args {
                    expr(a, out);
                }
            }
            Expr::Unary { operand, .. } | Expr::Cast { operand, .. } => expr(operand, out),
            Expr::Binary { lhs, rhs, .. } => {
                expr(lhs, out);
                expr(rhs, out);
            }
            Expr::If { cond, then, other } => {
                for part in [cond, then, other] {
                    expr(part, out);
                }
            }
            // The base of an index is a name, so only the index itself can hold a call.
            Expr::Index { index, .. } => expr(index, out),
            Expr::NewList { value, length } => {
                expr(value, out);
                expr(length, out);
            }
            Expr::Part { from, to, .. } => {
                expr(from, out);
                expr(to, out);
            }
            Expr::Number(_) | Expr::Int(_) | Expr::Bool(_) | Expr::Str(_) | Expr::Var(_) => {}
        }
    }
    for s in body {
        match s {
            Stmt::If { cond, body, other } => {
                expr(cond, out);
                collect_calls(body, out);
                collect_calls(other, out);
            }
            Stmt::While { cond, body } => {
                expr(cond, out);
                collect_calls(body, out);
            }
            Stmt::For { from, to, body, .. } => {
                expr(from, out);
                expr(to, out);
                collect_calls(body, out);
            }
            // A call can hide in any of these, and this walker is what the recursion check
            // reads. Missing one would let `result[r(i)] = 1` recurse without being seen.
            Stmt::ResultLen(e) => expr(e, out),
            Stmt::ResultSet { index, value } | Stmt::SetElem { index, value, .. } => {
                expr(index, out);
                expr(value, out);
            }
            Stmt::Return(e) | Stmt::Let { value: e, .. } | Stmt::Assign { value: e, .. } => {
                expr(e, out)
            }
            // A try-call is a call-graph EDGE. If it were not walked here, a cycle through
            // `try` would slip past `reject_recursion` and overflow the host's stack — which
            // kills the process, not just the call.
            Stmt::TryCall { callee, args, .. }
            | Stmt::Call { callee, args }
            | Stmt::LetMany { callee, args, .. } => {
                out.push(callee.clone());
                for a in args {
                    expr(a, out);
                }
            }
            Stmt::ReturnMany(values) => {
                for v in values {
                    expr(v, out);
                }
            }
            Stmt::Fail(_) | Stmt::ReturnNothing | Stmt::Break => {}
        }
    }
}

/// Reject direct and mutual recursion (DP-C2, SPEC-calls section 5.1).
///
/// Unlike `while` non-termination — which is the halting problem, and therefore documented
/// as a host contract rather than prevented — a cycle in the call graph is *decidable*, and
/// its consequence is worse: infinite recursion overflows the stack and kills the host
/// process. What can be prevented is prevented.
fn reject_recursion(module: &ast::Module) -> Result<(), TypeError> {
    let mut graph: HashMap<&str, Vec<String>> = HashMap::new();
    for f in &module.functions {
        let mut calls = Vec::new();
        collect_calls(&f.body, &mut calls);
        graph.insert(f.name.as_str(), calls);
    }

    // Iterative DFS with an explicit "on the current path" set, so the reported cycle is the
    // actual path rather than just the fact that one exists.
    #[derive(PartialEq, Clone, Copy)]
    enum Mark {
        Doing,
        Done,
    }
    let mut mark: HashMap<String, Mark> = HashMap::new();
    let mut path: Vec<String> = Vec::new();

    fn walk(
        name: &str,
        graph: &HashMap<&str, Vec<String>>,
        mark: &mut HashMap<String, Mark>,
        path: &mut Vec<String>,
    ) -> Result<(), TypeError> {
        match mark.get(name) {
            Some(Mark::Done) => return Ok(()),
            Some(Mark::Doing) => {
                let start = path.iter().position(|n| n == name).unwrap_or(0);
                let mut cycle: Vec<String> = path[start..].to_vec();
                cycle.push(name.to_string());
                return Err(TypeError::new(format!(
                    "recursion is not supported: {} — a recursive call can overflow the stack \
                     and kill the host process, so the call graph must be acyclic",
                    cycle.join(" -> ")
                )));
            }
            None => {}
        }
        mark.insert(name.to_string(), Mark::Doing);
        path.push(name.to_string());
        if let Some(callees) = graph.get(name) {
            for callee in callees {
                // Unknown callees are reported by the type checker with a better message.
                if graph.contains_key(callee.as_str()) {
                    walk(callee, graph, mark, path)?;
                }
            }
        }
        path.pop();
        mark.insert(name.to_string(), Mark::Done);
        Ok(())
    }

    for f in &module.functions {
        walk(&f.name, &graph, &mut mark, &mut path)?;
    }
    Ok(())
}

pub(crate) fn ir_type(t: Type) -> IrType {
    match t {
        Type::Several => IrType::Several,
        Type::Nothing => IrType::Nothing,
        Type::Str => IrType::Str,
        Type::F64 => IrType::F64,
        Type::Bool => IrType::Bool,
        Type::I32 => IrType::I32,
        Type::Array(e) => IrType::Array(match e {
            ast::ArrayElem::F64 => IrArrayElem::F64,
            ast::ArrayElem::Bool => IrArrayElem::Bool,
            ast::ArrayElem::I32 => IrArrayElem::I32,
        }),
    }
}

fn check_function(
    f: &ast::Function,
    errors: &Scope2,
    sigs: &Sigs,
) -> Result<IrFunction, TypeError> {
    let mut scope: Scope = HashMap::new();
    // Parameter names must be unique case-insensitively: distinct in C/Rust, but the
    // (case-insensitive) Delphi import unit would see `x` and `X` as the same param.
    let mut seen_params: HashSet<String> = HashSet::new();
    let mut params = Vec::with_capacity(f.params.len());
    // An EXPORTED parameter name is written into the `.h` and the `.pas`; an internal one is
    // not (measured: zero occurrences of either). So the languages it must avoid follow from
    // where it lands, not from a single global list — STATUS §4-2.
    let name_scope = if f.exported {
        crate::reserved::NameScope::Bindings
    } else {
        crate::reserved::NameScope::GeneratedModule
    };
    for p in &f.params {
        let targets = crate::reserved::reserving_targets_in(&p.name, name_scope);
        if !targets.is_empty() {
            return Err(TypeError::new(format!(
                "function '{}': parameter '{}' is a reserved word in {} — rename it",
                f.name,
                p.name,
                targets.join(", ")
            )));
        }
        // The generated header includes `<stdint.h>`, so its macros are already defined when
        // the declarations below them are read — and a macro is substituted, not shadowed.
        // Measured: a parameter named `INT32_MAX` emitted `double mlx_f(double INT32_MAX);`,
        // which the preprocessor turns into `double mlx_f(double 2147483647);`.
        if name_scope == crate::reserved::NameScope::Bindings {
            if let Some(header) = crate::reserved::included_macro(&p.name) {
                return Err(TypeError::new(format!(
                    "function '{}': parameter '{}' is a macro from <{header}>, which the \
                     generated header includes — the preprocessor would replace it with its \
                     value inside the declaration. Rename it.",
                    f.name, p.name
                )));
            }
        }
        // A parameter lands in the same emitted scope as the identifiers codegen injects, and
        // shadowing there is silent: a parameter named `__d` was captured by the `i32 /`
        // guard's divisor binding and made `__d / b` return 1 for every nonzero `b`.
        //
        // Scope-aware since the measurement in `reserved::generated_prefix_in`: for a name
        // that reaches the bindings the comparison is case-insensitive, because `ML_BUF` and
        // the generated `ml_buf` are one identifier to Delphi.
        if let Some(prefix) = crate::reserved::generated_prefix_in(&p.name, name_scope) {
            return Err(TypeError::new(format!(
                "function '{}': parameter '{}' starts with `{}`, which the compiler generates \
                 into the same scope — {}. Rename it.",
                f.name,
                p.name,
                prefix,
                crate::reserved::generated_prefix_reason(prefix)
            )));
        }
        reject_generated_item("parameter", &p.name, &f.name)?;
        // DP-R7: inside a `-> [T]!` function `result` names the buffer being returned.
        if p.name == RESULT && matches!(f.ret, Type::Array(_)) {
            return Err(TypeError::new(format!(
                "function '{}': parameter '{RESULT}' is taken — in a function declared \
                 `-> [T]!` that name is the returned array. Rename it",
                f.name
            )));
        }
        if !seen_params.insert(p.name.to_ascii_lowercase()) {
            return Err(TypeError::new(format!(
                "function '{}': duplicate parameter '{}' — parameter names must be unique case-insensitively (Delphi binding)",
                f.name, p.name
            )));
        }
        // DP-O5: an `out` parameter is export-only. It is a place the HOST supplies; an
        // internal function gives several values back as results (SPEC-several-results).
        if p.out && p.ty == Type::Str {
            return Err(TypeError::new(format!(
                "function '{}': parameter '{}' is `out string`, which is not supported — use \
                 `-> string!` instead, which delivers the string through the caller-allocates \
                 buffer (ml_buf/ml_cap/ml_needed). A function returns at most one string; \
                 several string outputs at once is not supported yet",
                f.name, p.name
            )));
        }
        if p.out && !f.exported {
            return Err(TypeError::new(format!(
                "function '{}': parameter '{}' is `out`, which is only allowed on an `export fn` \
                 — it is a place the host supplies. An internal function gives several values \
                 back as results: `-> (name: i32, name: i32)`",
                f.name, p.name
            )));
        }
        // An `out` array would have the module WRITE into host memory, which is a different
        // decision from borrowing it (SPEC-array-input 2.1). Refuse it rather than let the
        // read-only promise be true of some parameters and not others.
        if p.out && matches!(p.ty, Type::Array(_)) {
            return Err(TypeError::new(format!(
                "function '{}': parameter '{}' is an `out` array, which is not supported — an \
                 array parameter is BORROWED and read-only (D16 rule 1). Writing into the \
                 host's memory is a separate slice",
                f.name, p.name
            )));
        }
        // DP-A2: the companion is the compiler's name. A collision has to be loud, because
        // the alternative is two parameters with one name in the generated C.
        if matches!(p.ty, Type::Array(_)) {
            let companion = format!("{}_len", p.name);
            if let Some(clash) = f
                .params
                .iter()
                .find(|q| q.name.eq_ignore_ascii_case(&companion))
            {
                return Err(TypeError::new(format!(
                    "function '{}': parameter '{}' is an array, so the compiler appends a \
                     length parameter called '{companion}' — but '{}' is already declared. \
                     Rename one of them",
                    f.name, p.name, clash.name
                )));
            }
        }
        let ty = ir_type(p.ty);
        scope.insert(
            p.name.clone(),
            (
                ty,
                if p.out {
                    Binding::OutParam
                } else {
                    Binding::Param
                },
            ),
        );
        params.push(IrParam {
            name: p.name.clone(),
            ty,
            out: p.out,
        });
    }
    // The fallible ABI synthesizes an `out_value` out-param; a user param of that name would
    // collide in the generated Rust (Grok verify). Reject it with a clear message.
    //
    // Case-insensitively, because the collision the message describes is worse in the `.pas`
    // than in the Rust: measured, `export fn f(OUT_VALUE: f64) -> f64!` emitted
    // `function mlx_f(OUT_VALUE: Double; out out_value: Double)` — one Pascal identifier,
    // twice in one parameter list.
    if f.fallible
        && f.params
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case("out_value"))
    {
        return Err(TypeError::new(format!(
            "function '{}': parameter name 'out_value' is reserved in a fallible function \
             (it names the D17 out-param) — rename it",
            f.name
        )));
    }
    // SPEC-string-return: an exported string uses the Q12 caller-allocates protocol, which
    // means the module ALWAYS has a status to report — truncation is possible on every call. So
    // its `!` is mandatory (DP-T1), and the check below asks for it.
    // An array RETURN has a status to report on any call too: a host's buffer may be too small
    // (DP-R2), and a list for a caller in the module needs memory (SPEC-module-lists §2.4).
    // Where `result` and `return` may stand is a whole-body question -- see
    // `check_result_placement`.
    if matches!(f.ret, Type::Array(_)) && !f.fallible {
        let why = if f.exported {
            "the host's buffer may be too small on any call"
        } else {
            "there may be no memory for the list it gives"
        };
        return Err(TypeError::new(format!(
            "function '{}' returns an array, so it must be declared `-> {}!` -- {why}, and `!` \
             is how the surface says the status must be checked",
            f.name,
            spelled(&f.name, sigs)
        )));
    }
    check_result_placement(f)?;
    // An internal function has no buffer to be too small: the `!` is asked of it only for what
    // its own body does, further down (SPEC-text-functions §2.1).
    if f.ret == Type::Str && f.exported && !f.fallible {
        return Err(TypeError::new(format!(
            "function '{}' returns `string`, so it must be declared `-> string!` — the host \
             supplies the buffer (Q12), and a buffer too small is reported as a negative \
             status, so every call returns one. Write `-> string!` and the header will \
             declare `int32_t mlx_{}(…, char* ml_buf, int32_t ml_cap, int32_t* ml_needed)`",
            f.name, f.name
        )));
    }
    let ret = ir_type(f.ret);
    let body = check_block(&f.body, &scope, ret, &f.name, f.fallible, errors, sigs)?;
    // Every path must exit with a value (or `fail`); an `if` without `else` can fall through.
    // Caught here (frontend) as well as in codegen (backend safety net for directly-built IR).
    // An array function that declares `result <n>` has no `return` statement, and that is the
    // design rather than an omission: its elements are written through `result[i]`, and the end
    // of its body is its success. `check_result_placement` has refused a `return` in it.
    //
    // A function without a result has none either: the end of its body is its success.
    let ends_in_success = f.ret == Type::Nothing || uses_result(&f.body);
    if matches!(f.ret, Type::Array(_)) && !ends_in_success && !block_always_leaves(&body) {
        return Err(TypeError::new(format!(
            "function '{}' returns an array, and not on every path — end each with `return xs`, \
             a list or an array parameter, or with `fail`. Or declare the length first with \
             `{RESULT} <n>` and write the elements with `{RESULT}[i] = …`",
            f.name
        )));
    }
    if !ends_in_success && !block_always_leaves(&body) {
        return Err(TypeError::new(format!(
            "function '{}' may not return on all paths — end it with a `return`{}",
            f.name,
            if f.fallible { " or `fail`" } else { "" }
        )));
    }
    // DP-O2: every path that RETURNS must have assigned every `out` parameter. Same spirit as
    // the check above — decidable, and the alternative is a host reading its own uninitialised
    // stack variable and believing the module put it there.
    let outs: Vec<&str> = params
        .iter()
        .filter(|p| p.out)
        .map(|p| p.name.as_str())
        .collect();
    if !outs.is_empty() {
        let mut assigned: Vec<&str> = Vec::new();
        check_outs_assigned(&body, &outs, &mut assigned, &f.name)?;
        // With `result <n>` there is no `return`: the function succeeds by reaching the end of
        // its body, so the end is its one returning path and the top-level assignments are what
        // reach it.
        if ends_in_success {
            if let Some(missing) = outs.iter().find(|o| !assigned.contains(o)) {
                return Err(TypeError::new(format!(
                    "function '{}': `out` parameter '{missing}' is not assigned when the body \
                     ends — assign it at the top level of the body, or the host reads whatever \
                     was in its own variable",
                    f.name
                )));
            }
        }
    }

    // DP-A3. An out-of-range index leaves the function with a reserved negative status, and
    // D17 gives a function a status ONLY when it is declared `-> T!`. Without this, an
    // infallible function containing `xs[i]` would need an invisible status channel — the
    // exact shape #67 measured, where a domain code came back as an ordinary value.
    //
    // Checked here rather than in `check_expr` because that one cannot see the signature, and
    // because this is the same shape as the out-param pass above: a walk over the finished
    // body asking one question.
    if !f.fallible {
        // The memory a list needs may not be there, and that too is a status. Asked before the
        // index: whoever is told of the list is told what is new in this body.
        if let Some(list) = crate::ir::lists(&body).first() {
            return Err(TypeError::new(format!(
                "function '{}' makes the list '{list}', so it can fail — declare it `-> {}!`. \
                 There may be no memory for a list, which is reported as a reserved negative \
                 status, and D17 only gives a function a status when its signature says `!`",
                f.name,
                spelled(&f.name, sigs)
            )));
        }
        if let Some(array) = first_index(&body) {
            return Err(TypeError::new(format!(
                "function '{}' indexes '{array}', so it can fail — declare it `-> {}!`. An \
                 index outside 0..len is reported as a reserved negative status, and D17 only \
                 gives a function a status when its signature says `!`",
                f.name,
                spelled(&f.name, sigs)
            )));
        }
        // The same question about a span, asked the same way and for the same reason
        // (`SPEC-string-slice-compare` DP-C2). A span outside the string is a status rather
        // than `false`, because `false` would make "out of range" and "the bytes differ"
        // indistinguishable to the host — the silent wrong answer this repository has closed
        // four times by clamping.
        if crate::ir::compares_a_span(&body) {
            return Err(TypeError::new(format!(
                "function '{}' compares a `{BYTE_SLICE_BUILTIN}`, so it can fail — declare it \
                 `-> {}!`. A span outside the string is reported as a reserved negative \
                 status, and D17 only gives a function a status when its signature says `!`",
                f.name,
                spelled(&f.name, sigs)
            )));
        }
        // And about a returned piece that may have no text to give. An export never gets here
        // with one: its `!` was asked for above.
        if let Some(builtin) = crate::ir::piece_that_can_fail(&body) {
            return Err(TypeError::new(format!(
                "function '{}' returns a `{builtin}`, so it can fail — declare it `-> {}!`, and \
                 call it with `try`. Arguments it has no answer for are reported as a reserved \
                 negative status",
                f.name,
                spelled(&f.name, sigs)
            )));
        }
    }

    // Where a non-ASCII literal may sit — checked here for the same stated reason the two
    // above are: this is the layer that can walk a finished body, and `SPEC-non-ascii-literals`
    // §2.2 rejected two earlier designs that tried to do it at individual call sites.
    if let Some(lit) = crate::ir::non_ascii_literal_outside_output(&body) {
        return Err(TypeError::new(format!(
            "function '{}': the non-ASCII literal \"{lit}\" may only be RETURNED, not compared \
             or passed to another function. The module would hold its UTF-8 bytes, while a C \
             or Delphi host sending the same characters in its ANSI code page sends different \
             ones — the comparison would answer `false` with status 0 and no warning \
             (HOST_ABI.md, 문자열 파라미터 계약). Returning it is safe: the host receives the \
             bytes and the binding says they are UTF-8",
            f.name
        )));
    }

    Ok(IrFunction {
        name: f.name.clone(),
        params,
        ret,
        results: f.results.iter().map(|r| ir_type(r.ty)).collect(),
        // A text function runs only as part of a text that can fail, so it can (§2.3).
        fallible: f.fallible || f.ret == Type::Str,
        exported: f.exported,
        body,
    })
}

/// Definite assignment for `out` parameters (DP-O2).
///
/// Conservative and deliberately simple: an assignment inside a `while` or `for` body does NOT
/// count once control leaves it, because the body may not run. After an `if`, what every branch
/// that goes on has assigned counts; without an `else` one of them assigned nothing
/// (SPEC-else-min-max §2.1). A `return` inside any of these still sees the assignments made along
/// its own path, which is what makes the natural shape (`if c { t = 0  return … }`) compile.
///
/// `fail` is exempt (DP-O3): on a non-zero status the host reads no out-param at all.
fn check_outs_assigned<'a>(
    body: &'a [IrStmt],
    outs: &[&str],
    assigned: &mut Vec<&'a str>,
    fname: &str,
) -> Result<(), TypeError> {
    for s in body {
        match s {
            IrStmt::AssignOut { name, .. } => {
                if !assigned.contains(&name.as_str()) {
                    assigned.push(name.as_str());
                }
            }
            // Neither assigns a declared `out`, and neither leaves the function, so the
            // walk simply continues past them. They are named rather than wildcarded so that
            // a future statement which CAN complete a return path has to answer here.
            IrStmt::ResultLen(_)
            | IrStmt::ResultSet { .. }
            | IrStmt::NewList {
                to: IrListTo::Let { .. } | IrListTo::Assign(_),
                ..
            }
            | IrStmt::Push { .. }
            | IrStmt::SetElem { .. } => {}
            // The last three are only in internal functions, and those have no `out`.
            IrStmt::Return(_)
            | IrStmt::NewList {
                to: IrListTo::Return,
                ..
            }
            | IrStmt::ReturnNothing
            | IrStmt::ReturnMany(_)
            | IrStmt::CallMany {
                dest: IrManyDest::Return,
                ..
            } => {
                if let Some(missing) = outs.iter().find(|o| !assigned.contains(o)) {
                    return Err(TypeError::new(format!(
                        "function '{fname}': `out` parameter '{missing}' is not assigned on \
                         every path that returns — assign it before this `return`, or the host \
                         reads whatever was in its own variable"
                    )));
                }
            }
            IrStmt::If { body, other, .. } => {
                let mut after: Option<Vec<&str>> = None;
                for branch in [body, other] {
                    let mut inner = assigned.clone();
                    check_outs_assigned(branch, outs, &mut inner, fname)?;
                    // One that leaves, by a `break` too, has no say in what holds after the `if`.
                    if !block_always_leaves(branch) {
                        if let Some(before) = after {
                            inner.retain(|o| before.contains(o));
                        }
                        after = Some(inner);
                    }
                }
                // When every branch leaves, nothing after this `if` is ever asked.
                if let Some(after) = after {
                    *assigned = after;
                }
            }
            // A loop body may not run, so its assignments do not survive it. Returns inside
            // it are still checked, against the path that reaches them.
            IrStmt::While { body, .. } | IrStmt::For { body, .. } => {
                let mut inner = assigned.clone();
                check_outs_assigned(body, outs, &mut inner, fname)?;
            }
            // A try-call has two exits, and they are treated differently on purpose.
            //
            // Its FAILURE exit is exempt, exactly as `fail` is: on a non-zero status the host
            // reads no out-param (D17 DP-E3 + DP-O3), so an unassigned out on that path is
            // not a defect — it is the contract.
            //
            // Its SUCCESS path is what the destination decides, so this matches every
            // destination rather than naming two and letting a `TryCall { .. }` arm swallow
            // the rest. It used to do exactly that, and the hole was measurable: a new
            // returning destination would be demanded by `IrStmt::is_terminator` and silently
            // no-op HERE, which is DP-O2's own defect — an `out` never written while the host
            // is told the call succeeded.
            IrStmt::TryCall { dest, .. } => match dest {
                // If the destination IS an out parameter, that counts as assigning it.
                // `t = try g(x)` must satisfy DP-O2 the same way `t = 1` does; without this a
                // correct program would be rejected.
                IrTryDest::AssignOut(name) => {
                    if !assigned.contains(&name.as_str()) {
                        assigned.push(name.as_str());
                    }
                }
                // `return try g(x)` returns on success, so it is a return path like any other
                // and every out must already be assigned. Without this,
                // `export fn f(out t: i32) -> i32! { return try g(1) }` passes with `t` never
                // written — the host reads its own variable and believes the module wrote it.
                IrTryDest::Return => {
                    if let Some(missing) = outs.iter().find(|o| !assigned.contains(o)) {
                        return Err(TypeError::new(format!(
                            "function '{fname}': `out` parameter '{missing}' is not assigned \
                             on every path that returns — assign it before this `return`, or \
                             the host reads whatever was in its own variable"
                        )));
                    }
                }
                // Binding or assigning a local writes no out parameter and does not return.
                // Neither does a call that receives nothing.
                IrTryDest::Let { .. } | IrTryDest::Assign(_) | IrTryDest::Nothing => {}
            },
            // `break` is no return: what follows the loop is asked there, and counts nothing the
            // loop assigned.
            IrStmt::Fail(_)
            | IrStmt::Break
            | IrStmt::Let { .. }
            | IrStmt::Assign { .. }
            | IrStmt::CallMany {
                dest: IrManyDest::Let(_),
                ..
            } => {}
        }
    }
    Ok(())
}

fn check_block(
    stmts: &[Stmt],
    parent_scope: &Scope,
    ret: IrType,
    fname: &str,
    fallible: bool,
    errors: &Scope2,
    sigs: &Sigs,
) -> Result<Vec<IrStmt>, TypeError> {
    // Block scope (DP-L5): locals declared here extend a private copy of the scope and do not
    // leak to the parent block. Nested `if` bodies get their own copy the same way.
    let mut scope = parent_scope.clone();
    let mut out = Vec::with_capacity(stmts.len());
    for s in stmts {
        // The one statement that may become several.
        if let (Stmt::ReturnMany(values), true) = (s, ret != IrType::Nothing) {
            check_return_many(values, &scope, fname, sigs, &mut out)?;
            continue;
        }
        out.push(check_stmt(
            s, &mut scope, ret, fname, fallible, errors, sigs,
        )?);
    }
    // Anything after a `return`/`fail` is dead. Say that, instead of letting the
    // all-paths-return check below report "may not return on all paths" — which sends the
    // reader hunting for a missing `return` that is right there in front of them.
    //
    // `return try g(x)` counts too. It is a terminator by `ir::block_always_leaves`'s
    // reckoning — that is why the all-paths check accepts it — and this scan kept its OWN
    // list that matched only `Return` and `Fail`, so the two views of "ends the block"
    // disagreed. Measured: a `return 999` after a `return try half(n)` compiled and shipped a
    // `.dll`, while the same shape after a plain `return` was refused. The statement was dead
    // either way; only the report went missing.
    //
    // So there is no list here any more. `IrStmt::is_terminator` is the single answer both
    // views ask, and it is an exhaustive `match` — the compiler now demands an arm for a new
    // variant, which is the thing neither list did.
    let last = out.len().saturating_sub(1);
    if let Some(i) = out[..last].iter().position(|s| s.is_terminator()) {
        // Exempt from the crate's `wildcard_enum_match_arm` deny: this picks the WORD in a
        // message, not what goes into an artifact. A new terminator falling through here is
        // read by a person as a slightly wrong noun. Where it would actually matter is
        // `IrStmt::is_terminator`, one line above — and that is now an exhaustive `match`
        // precisely because the `matches!` list it replaced was invisible to this lint, which
        // is what let #161 happen.
        #[allow(clippy::wildcard_enum_match_arm)]
        let what = match &out[i] {
            IrStmt::Fail(_) => "`fail`",
            IrStmt::TryCall { .. } | IrStmt::CallMany { tried: true, .. } => "`return try`",
            IrStmt::If { .. } => "an `if` whose every branch ends with `return`, `fail` or `break`",
            _ => "`return`",
        };
        return Err(TypeError::new(format!(
            "function '{fname}': unreachable statement after {what} — everything following it \
             is dead code"
        )));
    }
    Ok(out)
}

/// A call to something this file does not declare. The whole set of built-ins is short enough to
/// print, which answers `abs`, `sqrt` and `to_text` alike without guessing what was meant.
///
/// `push` is no name to look up here: it stands alone as a statement, which
/// [`check_call_alone`] reads, so whoever asks has it in a value or behind a `try`.
fn unknown_function(fname: &str, callee: &str) -> TypeError {
    if callee == PUSH_BUILTIN {
        return TypeError::new(format!(
            "function '{fname}': `{PUSH_BUILTIN}` adds one element to the end of a list and gives \
             no value — it is a statement of its own, without `try`: `{PUSH_BUILTIN}(xs, value)`"
        ));
    }
    if is_sort(callee) {
        return TypeError::new(format!("function '{fname}': {}", sorting()));
    }
    TypeError::new(format!(
        "function '{fname}': unknown function '{callee}' — a function is declared in the same \
         file with `fn`, and the only built-ins are `floor`, `ceil`, `round`, `trunc`, \
         `{MIN_BUILTIN}`, `{MAX_BUILTIN}`, `{LEN_BUILTIN}`, `{BYTE_LEN_BUILTIN}`, \
         `{BYTE_SLICE_BUILTIN}`, `{FIXED_BUILTIN}`, `{GROUPED_BUILTIN}`, \
         `{POSITIONS_DESC_BUILTIN}`, `{POSITIONS_ASC_BUILTIN}` and the statement \
         `{PUSH_BUILTIN}(xs, value)`. An i32 becomes text with `n as string`"
    ))
}

/// What other languages call putting a list in order.
pub(crate) fn is_sort(name: &str) -> bool {
    matches!(name, "sort" | "sorted")
}

/// What someone who writes [`is_sort`] is told, as a function and as a method.
pub(crate) fn sorting() -> String {
    format!(
        "no list is put in order in place — `let order = {POSITIONS_ASC_BUILTIN}(xs)` gives the \
         positions of its elements, the smallest first (`{POSITIONS_DESC_BUILTIN}(xs)`: the \
         largest), and `xs[order[i]]` reads them in that order"
    )
}

/// Whether the name of one of the two that give positions runs from the largest.
fn positions_run_down(name: &str) -> Option<bool> {
    match name {
        POSITIONS_DESC_BUILTIN => Some(true),
        POSITIONS_ASC_BUILTIN => Some(false),
        _ => None,
    }
}

/// The built-ins whose text can only stand in a `return`.
fn is_text_builtin(name: &str) -> bool {
    matches!(name, BYTE_SLICE_BUILTIN | FIXED_BUILTIN | GROUPED_BUILTIN)
}

/// The built-ins that have no [`Sig`].
fn is_builtin(name: &str) -> bool {
    is_text_builtin(name)
        || matches!(name, LEN_BUILTIN | BYTE_LEN_BUILTIN)
        || chooser(name).is_some()
        || positions_run_down(name).is_some()
}

/// The operator a call to `min` or `max` lowers to. Unlike every other built-in, these two may be
/// declared by the module, and then its function is the one called (`SPEC-else-min-max` DP-AD4):
/// ask only after [`Sigs`] has no such name.
fn chooser(name: &str) -> Option<IrBinOp> {
    match name {
        MIN_BUILTIN => Some(IrBinOp::Min),
        MAX_BUILTIN => Some(IrBinOp::Max),
        _ => None,
    }
}

/// `min(a, b)` or `max(a, b)`: two i32 or two f64, both computed, left to right.
fn check_chooser(
    op: IrBinOp,
    name: &str,
    args: &[Expr],
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<IrExpr, TypeError> {
    let [lhs, rhs] = args else {
        let nested = if args.len() == 3 {
            format!(" — nest them: `{name}({name}(a, b), c)`")
        } else {
            String::new()
        };
        return Err(TypeError::new(format!(
            "function '{fname}': `{name}` takes exactly two arguments, found {}{nested}",
            args.len()
        )));
    };
    let lhs = check_expr(lhs, scope, fname, sigs)?;
    let rhs = check_expr(rhs, scope, fname, sigs)?;
    if lhs.ty != rhs.ty || !matches!(lhs.ty, IrType::I32 | IrType::F64) {
        let convert = match (lhs.ty, rhs.ty) {
            (IrType::I32, IrType::F64) | (IrType::F64, IrType::I32) => {
                " — there is no implicit conversion, so add `as f64` to the i32"
            }
            _ => "",
        };
        return Err(TypeError::new(format!(
            "function '{fname}': `{name}` takes two i32 or two f64, found {} and {}{convert}",
            lhs.ty, rhs.ty
        )));
    }
    Ok(IrExpr {
        ty: lhs.ty,
        kind: IrExprKind::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        },
    })
}

/// `try` before a name this file does not declare. Three built-ins can fail and take no mark,
/// so an author who has just written `try clock(n)` writes `try byte_slice(…)` next.
fn unknown_tried(fname: &str, callee: &str) -> TypeError {
    if is_builtin(callee) {
        return TypeError::new(format!(
            "function '{fname}': `{callee}` is a built-in, and `try` marks only calls to \
             functions of this file. Drop the `try`"
        ));
    }
    unknown_function(fname, callee)
}

/// `try f(args)` in one of the three statement positions (SPEC-fallible-calls).
///
/// Every rejection here names the fix, because the message this replaces was a dead end:
/// "cannot be called in an expression yet" told the author nothing they could act on.
#[allow(clippy::too_many_arguments)]
fn check_try_call(
    dest: &ast::TryDest,
    callee: &str,
    args: &[Expr],
    scope: &mut Scope,
    ret: IrType,
    fname: &str,
    fallible: bool,
    sigs: &Sigs,
) -> Result<IrStmt, TypeError> {
    if *dest == ast::TryDest::Nothing {
        return check_call_alone(true, callee, args, scope, fname, sigs);
    }
    let Some(sig) = sigs.get(callee) else {
        return Err(unknown_tried(fname, callee));
    };
    if !sig.results.is_empty() {
        return match dest {
            ast::TryDest::Return => check_call_many(None, true, callee, args, scope, fname, sigs),
            ast::TryDest::Let { .. } | ast::TryDest::Assign(_) | ast::TryDest::Nothing => {
                Err(not_one_value(callee, scope, fname, sigs))
            }
        };
    }
    // Text is not received: it is the one piece of what is returned, or it is refused.
    if sig.ret == IrType::Str {
        return match dest {
            ast::TryDest::Return if ret == IrType::Str => Ok(IrStmt::Return(text_call(
                callee, true, args, scope, fname, sigs,
            )?)),
            ast::TryDest::Return => Err(returns_another_type(fname, sig.ret, sigs)),
            ast::TryDest::Let { .. } | ast::TryDest::Assign(_) | ast::TryDest::Nothing => {
                Err(text_is_a_piece(callee, fname, sigs))
            }
        };
    }
    refuse_no_value(callee, fname, sigs)?;
    refuse_misused_try(callee, fname, sigs)?;
    let checked = check_args(args, callee, scope, fname, sigs)?;
    let ty = sig.ret;

    let ir_dest = match dest {
        ast::TryDest::Nothing => IrTryDest::Nothing,
        ast::TryDest::Return => {
            if ty != ret {
                return Err(returns_another_type(fname, ty, sigs));
            }
            IrTryDest::Return
        }
        ast::TryDest::Let { name, mutable } => {
            // A try-let binds a name like any other binding form. It once inserted straight into
            // the scope map, which let `let v = try g(v)` silently shadow the parameter `v`.
            check_local_name(name, scope, ret, fname, fallible)?;
            scope.insert(
                name.clone(),
                (
                    ty,
                    if *mutable {
                        Binding::LetMut
                    } else {
                        Binding::Let
                    },
                ),
            );
            IrTryDest::Let {
                name: name.clone(),
                mutable: *mutable,
            }
        }
        ast::TryDest::Assign(name) => {
            let (dty, binding) = match scope.get(name) {
                Some(&(t, b)) => (t, b),
                None => {
                    return Err(TypeError::new(format!(
                        "function '{fname}': unknown variable '{name}' — assignment needs a \
                         `let mut` local or an `out` parameter in scope"
                    )))
                }
            };
            if dty != ty {
                return Err(TypeError::new(format!(
                    "function '{fname}': cannot assign {ty} to '{name}' of type {dty} — type \
                     mismatch"
                )));
            }
            match binding {
                Binding::LetMut => IrTryDest::Assign(name.clone()),
                Binding::OutParam => IrTryDest::AssignOut(name.clone()),
                Binding::Let => {
                    return Err(TypeError::new(format!(
                        "function '{fname}': '{name}' is not mutable — declare it `let mut`"
                    )))
                }
                Binding::Received => return Err(changes_a_received_name(fname, name)),
                Binding::Loop => return Err(assigns_the_loop_variable(fname, name)),
                Binding::Param => {
                    return Err(TypeError::new(format!(
                        "function '{fname}': cannot assign to parameter '{name}' — parameters \
                         are immutable (D16: an argument is borrowed for the call)"
                    )))
                }
            }
        }
    };

    Ok(IrStmt::TryCall {
        dest: ir_dest,
        callee: callee.to_string(),
        args: checked,
        ty,
    })
}

/// `[try] f(args)` as a statement of its own (SPEC-check-functions §2.2). It receives nothing,
/// so the callee has to be a function that gives nothing.
fn check_call_alone(
    tried: bool,
    callee: &str,
    args: &[Expr],
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<IrStmt, TypeError> {
    let Some(sig) = sigs.get(callee) else {
        if callee == PUSH_BUILTIN && !tried {
            return check_push(args, scope, fname, sigs);
        }
        return Err(if is_text_builtin(callee) {
            TypeError::new(format!(
                "function '{fname}': `{callee}` gives text, and nothing here receives it — a \
                 text is returned: `return {callee}(…)`"
            ))
        } else if positions_run_down(callee).is_some() {
            TypeError::new(format!(
                "function '{fname}': `{callee}` changes no list — it gives a new one, of \
                 positions, and nothing here receives it: write `let order = {callee}(…)`"
            ))
        } else if is_builtin(callee) {
            TypeError::new(format!(
                "function '{fname}': `{callee}` gives a value, and nothing here receives it — \
                 write `let value = {callee}(…)`"
            ))
        } else {
            unknown_function(fname, callee)
        });
    };
    if !sig.results.is_empty() {
        return Err(not_one_value(callee, scope, fname, sigs));
    }
    if sig.ret != IrType::Nothing {
        refuse_no_value(callee, fname, sigs)?;
        let form = receiving_form(callee, scope, fname, sigs);
        let own = if sig.fallible {
            own_mark(fname, sigs)
        } else {
            String::new()
        };
        let only_checks = if sig.fallible && !sig.exported {
            format!(
                ". If '{callee}' only checks something, it needs no result: declare it \
                 `fn {callee}(…)!`"
            )
        } else {
            String::new()
        };
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' returns {}, and nothing here receives it — write \
             `{form}`{own}{only_checks}",
            sig.ret
        )));
    }
    if !tried {
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' can fail, and a call that can is marked — write \
             `try {callee}(…)`{}",
            own_mark(fname, sigs)
        )));
    }
    refuse_misused_try(callee, fname, sigs)?;
    Ok(IrStmt::TryCall {
        dest: IrTryDest::Nothing,
        callee: callee.to_string(),
        args: check_args(args, callee, scope, fname, sigs)?,
        ty: IrType::Nothing,
    })
}

/// The rest of a message that tells `fname` to write a `try`: empty when it can fail already.
/// Told only about the `try`, the author would meet this next.
fn own_mark(fname: &str, sigs: &Sigs) -> String {
    if sigs[fname].fallible {
        return String::new();
    }
    format!(
        ", and declare '{fname}' `-> {}!` so the failure can leave",
        spelled(fname, sigs)
    )
}

/// `return <something>` in a function without a result. `called` is the function whose call is
/// the whole of what is returned; a call with `try` comes without `values`.
fn returns_from_a_check(
    values: &[Expr],
    called: Option<&str>,
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> TypeError {
    // The type as it would be declared.
    let found = || -> Result<String, TypeError> {
        if let Some(callee) = called {
            match sigs.get(callee) {
                Some(sig) if sig.ret == IrType::Nothing => {
                    return Err(no_result_to_use(callee, fname, sigs))
                }
                Some(_) => return Ok(spelled(callee, sigs)),
                None if values.is_empty() => return Err(unknown_tried(fname, callee)),
                None => {}
            }
        }
        let types = values
            .iter()
            .map(|v| Ok(check_bound(v, scope, fname, sigs)?.ty()))
            .collect::<Result<Vec<_>, TypeError>>()?;
        Ok(match types.as_slice() {
            [one] => one.to_string(),
            several => {
                let each: Vec<String> = several.iter().map(|ty| format!("name: {ty}")).collect();
                format!("({})", each.join(", "))
            }
        })
    };
    match found() {
        Err(e) => e,
        Ok(ty) => TypeError::new(format!(
            "function '{fname}' has no result, so there is no value to return. Write `return` \
             alone to leave with success, or declare the result: `-> {ty}!`"
        )),
    }
}

/// A function without a result, standing where a value belongs (SPEC-check-functions §2.2).
fn no_result_to_use(callee: &str, fname: &str, sigs: &Sigs) -> TypeError {
    TypeError::new(format!(
        "function '{fname}': '{callee}' has no result — it succeeds or it fails, and there is \
         no value to receive or use. Write `try {callee}(…)` on a line of its own{}",
        own_mark(fname, sigs)
    ))
}

/// `return` of one value whose type is not what the function declares.
fn returns_another_type(fname: &str, found: IrType, sigs: &Sigs) -> TypeError {
    let own = &sigs[fname];
    if own.ret == IrType::Several {
        let names: Vec<&str> = own
            .results
            .iter()
            .map(|(name, _)| name.as_deref().unwrap_or("_"))
            .collect();
        return TypeError::new(format!(
            "function '{fname}' has {} results, and this returns one {found} — write every \
             result: `return ({})`",
            names.len(),
            names.join(", ")
        ));
    }
    TypeError::new(format!(
        "function '{fname}': return type mismatch: expected {}, found {found}",
        own.ret
    ))
}

/// The two rules about writing `try`.
fn refuse_misused_try(callee: &str, fname: &str, sigs: &Sigs) -> Result<(), TypeError> {
    // The marker is checked in BOTH directions, so it can never lie: a fallible callee
    // without `try` is rejected at the call site, and `try` on an infallible one here.
    if !sigs[callee].fallible {
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' is not fallible, so `try` does not apply — it \
             cannot fail, and there is no status to propagate. Drop the `try`"
        )));
    }
    // DP-F4: a non-fallible caller has no status channel to leave through. Inferring `!` from
    // the body would change the exported ABI with no change to the source, which D17 already
    // rejected (DP-E1); defaulting is the silent-wrong-answer shape this repo keeps meeting.
    if !sigs[fname].fallible {
        return Err(TypeError::new(format!(
            "function '{fname}': `try` needs a status to propagate into, but '{fname}' is not \
             fallible — declare it `-> {}!` so the failure can leave, or handle the case \
             without calling '{callee}'",
            spelled(fname, sigs)
        )));
    }
    Ok(())
}

/// A function that returns text, nothing, or an array beside `out` parameters has no VALUE a
/// module function could receive. (Text has a place all the same, as a piece of a `return`:
/// [`text_call`]; and a call that gives nothing is a statement: [`check_call_alone`]. This is
/// asked where the call stands anywhere else.)
///
/// (DP-F5 lifted by SPEC-export-wrappers.) An exported callee as such is fine: every function
/// has ONE body in the Rust-native shape and `export` means only "also visible outside" (DP-C3).
fn refuse_no_value(callee: &str, fname: &str, sigs: &Sigs) -> Result<(), TypeError> {
    let sig = &sigs[callee];
    if sig.ret == IrType::Nothing {
        return Err(no_result_to_use(callee, fname, sigs));
    }
    if sig.ret == IrType::Str {
        return Err(text_is_a_piece(callee, fname, sigs));
    }
    if matches!(sig.ret, IrType::Array(_)) && !sig.outs.is_empty() {
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' returns an array and has `out` parameters as well, so \
             only a host can call it — inside the module a call receives one list, and nothing \
             receives the rest. Move the work into an internal `fn … -> {}!` that both of them \
             call",
            sig.ret
        )));
    }
    Ok(())
}

/// A call to a function that returns text, standing where a text cannot (SPEC-text-functions
/// §2.5). It shows the call itself, with the mark it needs, in the place it can have.
fn text_is_a_piece(callee: &str, fname: &str, sigs: &Sigs) -> TypeError {
    let sig = &sigs[callee];
    if !sig.outs.is_empty() {
        return text_with_outs(callee, fname);
    }
    let marker = if sig.fallible { "try " } else { "" };
    TypeError::new(format!(
        "function '{fname}': '{callee}' returns text, and a module has nowhere to keep one — a \
         call to it is a piece of what is returned, alone or joined with `+`, in a function that \
         returns a string: `return {marker}{callee}(…)`, or `return \"…\" + {marker}{callee}(…)`"
    ))
}

fn text_with_outs(callee: &str, fname: &str) -> TypeError {
    TypeError::new(format!(
        "function '{fname}': '{callee}' returns text and has `out` parameters as well, so only a \
         host can call it — inside the module its text is a piece of a `return`, and a `return` \
         has nowhere to receive the rest. Move the text into an internal `fn … -> string!` that \
         both of them call"
    ))
}

/// `[try] f(args)` as a piece of a returned text (SPEC-text-functions §2.2).
fn text_call(
    callee: &str,
    tried: bool,
    args: &[Expr],
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<IrExpr, TypeError> {
    let sig = &sigs[callee];
    if !sig.outs.is_empty() {
        return Err(text_with_outs(callee, fname));
    }
    if tried {
        refuse_misused_try(callee, fname, sigs)?;
    } else if sig.fallible {
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' can fail, and each piece that can is marked where it \
             stands — write `try {callee}(…)`{}",
            own_mark(fname, sigs)
        )));
    }
    Ok(IrExpr {
        ty: IrType::Str,
        kind: IrExprKind::TextCall {
            name: callee.to_string(),
            args: check_args(args, callee, scope, fname, sigs)?,
        },
    })
}

/// The expression of a `return` in a function that returns text: a `+` chain whose pieces may
/// be text calls. This walk IS the rule of where such a call may stand — everything that is
/// neither a `+` nor a text call goes to [`check_expr`], which refuses one at any depth.
fn check_text(e: &Expr, scope: &Scope, fname: &str, sigs: &Sigs) -> Result<IrExpr, TypeError> {
    let is_text = |name: &str| sigs.get(name).is_some_and(|sig| sig.ret == IrType::Str);
    match e {
        Expr::Call { name, args } if is_text(name) => {
            text_call(name, false, args, scope, fname, sigs)
        }
        Expr::TryCall { name, args } if is_text(name) => {
            text_call(name, true, args, scope, fname, sigs)
        }
        Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
        } => {
            let lhs = check_text(lhs, scope, fname, sigs)?;
            let rhs = check_text(rhs, scope, fname, sigs)?;
            let (op, ty) = check_binop(BinOp::Add, lhs.ty, rhs.ty, fname)?;
            Ok(IrExpr {
                ty,
                kind: IrExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
            })
        }
        Expr::Number(_)
        | Expr::Str(_)
        | Expr::Int(_)
        | Expr::Bool(_)
        | Expr::Var(_)
        | Expr::Call { .. }
        | Expr::TryCall { .. }
        | Expr::Unary { .. }
        | Expr::Cast { .. }
        | Expr::Binary { .. }
        // Its branches hold no built text, so nothing in it is a piece of this one.
        | Expr::If { .. }
        | Expr::Index { .. }
        | Expr::NewList { .. }
        | Expr::Part { .. } => check_expr(e, scope, fname, sigs),
    }
}

/// `try f(…)` inside a larger expression, where it is not a piece of a returned text. The
/// mistakes that are wrong in any position come first, in the words they have elsewhere.
fn misplaced_try(callee: &str, scope: &Scope, fname: &str, sigs: &Sigs) -> TypeError {
    let Some(sig) = sigs.get(callee) else {
        return unknown_tried(fname, callee);
    };
    if !sig.results.is_empty() {
        return not_one_value(callee, scope, fname, sigs);
    }
    let wrong_anywhere =
        refuse_no_value(callee, fname, sigs).and_then(|()| refuse_misused_try(callee, fname, sigs));
    if let Err(e) = wrong_anywhere {
        return e;
    }
    TypeError::new(format!(
        "function '{fname}': '{callee}' can fail, and a value that can is received before it is \
         used — write `let x = try {callee}(…)` first, and `x` here. Inside a larger expression \
         `try` marks only a piece of a returned text"
    ))
}

/// The arguments of a call, whichever form it stands in.
fn check_args(
    args: &[Expr],
    callee: &str,
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<Vec<IrExpr>, TypeError> {
    let sig = &sigs[callee];
    if args.len() != sig.params.len() {
        // A host passes a place for each `out`; inside the module they come back as results.
        let outs = if sig.outs.is_empty() {
            ""
        } else {
            ". An `out` parameter is not an argument here — it is received, with the return value"
        };
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' expects {} argument(s), found {}{outs}",
            sig.params.len(),
            args.len()
        )));
    }
    let mut checked = Vec::with_capacity(args.len());
    for (i, (arg, want)) in args.iter().zip(sig.params.iter()).enumerate() {
        let arg = check_expr(arg, scope, fname, sigs)?;
        if arg.ty != *want {
            return Err(TypeError::new(format!(
                "function '{fname}': '{callee}' argument {} expects {want}, found {}",
                i + 1,
                arg.ty
            )));
        }
        // A borrowed string may be passed on; a built one may not (DP-K3): `a + b` and
        // `n as string` are bytes written straight into the host's buffer, and the callee would
        // receive a pointer to bytes that were never written anywhere.
        reject_built_string(&arg, fname, &format!("as argument {} to '{callee}'", i + 1))?;
        checked.push(arg);
    }
    Ok(checked)
}

/// `let (…) = [try] f(…)` when `names` is given, `return [try] f(…)` when it is not
/// (SPEC-several-results §2.2, §2.3).
fn check_call_many(
    names: Option<&[Option<String>]>,
    tried: bool,
    callee: &str,
    args: &[Expr],
    scope: &mut Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<IrStmt, TypeError> {
    let own = &sigs[fname];
    let received = |names: &[Option<String>]| -> String {
        let each: Vec<&str> = names.iter().map(|n| n.as_deref().unwrap_or("_")).collect();
        format!("let ({})", each.join(", "))
    };
    let one_name = || -> &str {
        let given = names.and_then(|names| names.iter().flatten().next());
        given.map_or("a", String::as_str)
    };
    let Some(sig) = sigs.get(callee) else {
        return Err(match callee {
            BYTE_SLICE_BUILTIN | FIXED_BUILTIN | GROUPED_BUILTIN => TypeError::new(format!(
                "function '{fname}': `{callee}` has one result, a string, and there is nowhere \
                 for one to live in a local — write it in the `return`"
            )),
            LEN_BUILTIN
            | BYTE_LEN_BUILTIN
            | MIN_BUILTIN
            | MAX_BUILTIN
            | POSITIONS_DESC_BUILTIN
            | POSITIONS_ASC_BUILTIN => TypeError::new(format!(
                "function '{fname}': `{callee}` has one result — write `let {} = {callee}(…)`",
                one_name()
            )),
            _ => unknown_function(fname, callee),
        });
    };
    refuse_no_value(callee, fname, sigs)?;
    let marker = if sig.fallible { "try " } else { "" };
    if sig.results.is_empty() {
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' has one result — write \
             `let {} = {marker}{callee}(…)`",
            one_name()
        )));
    }
    if names.is_none() && own.ret != IrType::Several {
        return Err(not_one_value(callee, scope, fname, sigs));
    }
    if tried {
        refuse_misused_try(callee, fname, sigs)?;
    } else if sig.fallible {
        let form = match names {
            Some(names) => format!("{} = try {callee}(…)", received(names)),
            None => format!("return try {callee}(…)"),
        };
        return Err(TypeError::new(format!(
            "function '{fname}': '{callee}' is fallible, so it is called with `try` and its \
             failure propagates: `{form}`"
        )));
    }
    let args = check_args(args, callee, scope, fname, sigs)?;

    let count = names.map_or(own.results.len(), <[_]>::len);
    if count != sig.results.len() {
        let (has, listed) = (sig.results.len(), result_names(sig));
        return Err(TypeError::new(match names {
            Some(_) => format!(
                "function '{fname}': '{callee}' has {has} results {listed}, and this receives \
                 {count} — write one name for each, and `_` for one you do not use"
            ),
            None => format!(
                "function '{fname}': '{callee}' has {has} results {listed}, and '{fname}' \
                 returns {count} results {} — receive them first and return each one",
                result_names(own)
            ),
        }));
    }
    let dest = match names {
        Some(names) => {
            for (i, name) in names.iter().enumerate() {
                let Some(name) = name else { continue };
                if let Some(j) = misplaced(name, i, sig) {
                    return Err(TypeError::new(format!(
                        "function '{fname}': '{name}' is result {} of '{callee}' and is \
                         received as result {} — the results are {}. Put the name in its place, \
                         or receive this result under another one",
                        j + 1,
                        i + 1,
                        result_names(sig)
                    )));
                }
            }
            let mut typed = Vec::with_capacity(names.len());
            for (name, (_, ty)) in names.iter().zip(&sig.results) {
                let Some(name) = name else {
                    typed.push(None);
                    continue;
                };
                check_local_name(name, scope, own.ret, fname, own.fallible)?;
                scope.insert(name.clone(), (*ty, Binding::Received));
                typed.push(Some((name.clone(), *ty)));
            }
            IrManyDest::Let(typed)
        }
        None => {
            for (i, ((theirs, ty), (ours, want))) in
                sig.results.iter().zip(&own.results).enumerate()
            {
                if let Some(j) = theirs.as_deref().and_then(|name| misplaced(name, i, own)) {
                    return Err(TypeError::new(format!(
                        "function '{fname}': '{}' is result {} of '{callee}' {} and result {} \
                         of '{fname}' {}, so handing the results on would change what it means. \
                         If this order is meant, receive them under other names and return \
                         those: `let (a, b) = …`, then `return (a, b)`",
                        theirs.as_deref().unwrap_or("_"),
                        i + 1,
                        result_names(sig),
                        j + 1,
                        result_names(own)
                    )));
                }
                if ty != want {
                    return Err(TypeError::new(format!(
                        "function '{fname}': result {} ('{}') is {want}, and '{callee}' gives \
                         {ty} there — there is no implicit conversion",
                        i + 1,
                        ours.as_deref().unwrap_or("_")
                    )));
                }
            }
            IrManyDest::Return
        }
    };
    Ok(IrStmt::CallMany {
        dest,
        tried,
        callee: callee.to_string(),
        args,
        outs: sig.outs.clone(),
    })
}

/// SPEC-several-results §2.3. `name` stands at position `at`: is it the name of a DIFFERENT
/// result of `sig`? Two results of one type swap without a type error, so the name is what
/// tells. A name that is no result's says nothing, and nothing is asked of it.
fn misplaced(name: &str, at: usize, sig: &Sig) -> Option<usize> {
    let declared = sig
        .results
        .iter()
        .position(|(n, _)| n.as_deref() == Some(name))?;
    (declared != at).then_some(declared)
}

/// `return (<e>, <e>, …)`, appended to `out`.
///
/// Where a list is among the values, each is a local before any is handed over: in the order they
/// are written, what has to be computed gets a statement of its own, and so does a list that has
/// to be copied (SPEC-lists-among-results §2.2). What walks a body then finds a list, a part and
/// their failures in the statements it knows, and a backend moves names and nothing else.
fn check_return_many(
    values: &[Expr],
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
    out: &mut Vec<IrStmt>,
) -> Result<(), TypeError> {
    let own = &sigs[fname];
    if own.ret == IrType::Several {
        if values.len() != own.results.len() {
            return Err(TypeError::new(format!(
                "function '{fname}' has {} results {}, and this returns {}",
                own.results.len(),
                result_names(own),
                values.len()
            )));
        }
        for (i, value) in values.iter().enumerate() {
            let Expr::Var(name) = value else { continue };
            if let Some(j) = misplaced(name, i, own) {
                return Err(TypeError::new(format!(
                    "function '{fname}': '{name}' is result {} of '{fname}' and is returned as \
                     result {} — the results are {}. Put it in its place, or give the value \
                     another name first",
                    j + 1,
                    i + 1,
                    result_names(own)
                )));
            }
        }
    }
    let values = values
        .iter()
        .map(|v| check_bound(v, scope, fname, sigs))
        .collect::<Result<Vec<_>, _>>()?;
    let has_a_list = values.iter().any(|v| matches!(v, Bound::List(..)));
    if own.ret != IrType::Several {
        let each: Vec<String> = values.iter().map(|v| format!("name: {}", v.ty())).collect();
        return Err(TypeError::new(format!(
            "function '{fname}' has one result, {}, and this returns {}. An internal function \
             declares several as `-> ({}){}`; an `export fn` gives numbers to the host through \
             `out` parameters",
            own.ret,
            values.len(),
            each.join(", "),
            if own.fallible || has_a_list { "!" } else { "" }
        )));
    }
    for (i, (value, (name, want))) in values.iter().zip(&own.results).enumerate() {
        if value.ty() != *want {
            return Err(TypeError::new(format!(
                "function '{fname}': result {} ('{}') is {want}, found {} — there is no \
                 implicit conversion",
                i + 1,
                name.as_deref().unwrap_or("_"),
                value.ty()
            )));
        }
    }

    // The lists of this function that are handed over as they are: a parameter is somebody
    // else's, and of a name that stands more than once only the last can be the list itself.
    let mut handed: Vec<Option<String>> = Vec::with_capacity(values.len());
    for (i, value) in values.iter().enumerate() {
        let name = value.copied().filter(|name| {
            !matches!(scope.get(*name), Some((_, Binding::Param)))
                && !values[i + 1..].iter().any(|v| v.copied() == Some(*name))
        });
        handed.push(name.map(str::to_string));
    }
    let mut each = Vec::with_capacity(values.len());
    for (i, (value, handed)) in values.into_iter().zip(handed).enumerate() {
        let ty = value.ty();
        let name = handed.unwrap_or_else(|| format!("__result{i}"));
        match value {
            Bound::Value(value) if !has_a_list => {
                each.push(value);
                continue;
            }
            Bound::Value(value) => out.push(IrStmt::Let {
                name: name.clone(),
                value,
                mutable: false,
            }),
            Bound::List(_, IrListFrom::Copy(array)) if array == name => {}
            Bound::List(elem, from) => out.push(IrStmt::NewList {
                to: IrListTo::Let {
                    name: name.clone(),
                    mutable: false,
                },
                elem,
                from,
            }),
        }
        each.push(IrExpr {
            ty,
            kind: IrExprKind::Var(name),
        });
    }
    out.push(IrStmt::ReturnMany(each));
    Ok(())
}

/// Does anything in this body name `result` as the array that is returned?
fn uses_result(body: &[Stmt]) -> bool {
    body.iter().any(|s| match s {
        Stmt::ResultLen(_) | Stmt::ResultSet { .. } => true,
        Stmt::If { body, other, .. } => uses_result(body) || uses_result(other),
        Stmt::While { body, .. } | Stmt::For { body, .. } => uses_result(body),
        Stmt::SetElem { .. }
        | Stmt::Return(_)
        | Stmt::ReturnNothing
        | Stmt::Break
        | Stmt::ReturnMany(_)
        | Stmt::Fail(_)
        | Stmt::Let { .. }
        | Stmt::Assign { .. }
        | Stmt::Call { .. }
        | Stmt::TryCall { .. }
        | Stmt::LetMany { .. } => false,
    })
}

/// Is there a `return` of any kind in this body?
fn has_return(body: &[Stmt]) -> bool {
    body.iter().any(|s| match s {
        Stmt::Return(_) | Stmt::ReturnNothing | Stmt::ReturnMany(_) => true,
        Stmt::TryCall { dest, .. } => *dest == ast::TryDest::Return,
        Stmt::If { body, other, .. } => has_return(body) || has_return(other),
        Stmt::While { body, .. } | Stmt::For { body, .. } => has_return(body),
        Stmt::ResultLen(_)
        | Stmt::ResultSet { .. }
        | Stmt::SetElem { .. }
        | Stmt::Break
        | Stmt::Fail(_)
        | Stmt::Let { .. }
        | Stmt::Assign { .. }
        | Stmt::Call { .. }
        | Stmt::LetMany { .. } => false,
    })
}

/// Is a local of this body called `result`?
fn names_a_local_result(body: &[Stmt]) -> bool {
    let is = |name: &String| name == RESULT;
    body.iter().any(|s| match s {
        Stmt::Let { name, .. } => is(name),
        Stmt::TryCall { dest, .. } => match dest {
            ast::TryDest::Let { name, .. } => is(name),
            ast::TryDest::Assign(_) | ast::TryDest::Return | ast::TryDest::Nothing => false,
        },
        Stmt::LetMany { names, .. } => names.iter().flatten().any(is),
        Stmt::For { var, body, .. } => is(var) || names_a_local_result(body),
        Stmt::If { body, other, .. } => names_a_local_result(body) || names_a_local_result(other),
        Stmt::While { body, .. } => names_a_local_result(body),
        Stmt::ResultLen(_)
        | Stmt::ResultSet { .. }
        | Stmt::SetElem { .. }
        | Stmt::Return(_)
        | Stmt::ReturnNothing
        | Stmt::Break
        | Stmt::ReturnMany(_)
        | Stmt::Fail(_)
        | Stmt::Assign { .. }
        | Stmt::Call { .. } => false,
    })
}

/// DP-R7: inside a `-> [T]!` function `result` names the array that is returned.
fn local_result_is_taken(fname: &str) -> TypeError {
    TypeError::new(format!(
        "function '{fname}': local '{RESULT}' is taken — in a function declared `-> [T]!` that \
         name is the returned array. Rename it"
    ))
}

/// Where `result` may appear, answered over the whole body (SPEC-array-return §2.4).
///
/// An array function gives its array in one of two ways, and not in both (SPEC-module-lists
/// §2.3): it declares `result <n>` and writes the elements, or it `return`s a list. The rest of
/// this is about the first.
///
/// **This is the rule the slice exists to protect.** `result n` is where the capacity check
/// is emitted, so it has to run before the first element write ON EVERY PATH. The draft SPEC
/// said "exactly one, and before the writes", and the launch review showed that is not enough:
///
/// ```text
/// if b { result n }      // exactly one, and it precedes the write
/// result[0] = 1          // ...but when b is false, nothing checked the capacity
/// ```
///
/// Dominance is the property actually needed. Rather than build a dataflow pass to compute it,
/// `result` is confined to the function's top-level block, where dominance is immediate. That
/// is a narrower rule than dominance — a `result` inside `if true { }` would be safe and is
/// still refused — and the message says so, because being told the real rule is worth more
/// than being allowed the odd extra program.
///
/// §2.4b (DP-R9 = a′) adds the other half: once `result` has run, `*ml_needed` is written and
/// the buffer is zero-filled, so a later failure cannot leave them untouched the way Q12
/// promises. The failures the compiler can see statically — `fail` and `try` — are refused
/// after it, which keeps the protocol intact for every case except an out-of-range write.
fn check_result_placement(f: &ast::Function) -> Result<(), TypeError> {
    let returns_array = matches!(f.ret, Type::Array(_));

    if returns_array {
        // Before the question of two ways: a list called `result` looks like both.
        if names_a_local_result(&f.body) {
            return Err(local_result_is_taken(&f.name));
        }
        if !uses_result(&f.body) {
            return Ok(());
        }
        if has_return(&f.body) {
            return Err(TypeError::new(format!(
                "function '{}' returns an array and mixes the two ways to give it, `{RESULT} \
                 <n>` and `return`. Use one of the two: write the elements with `{RESULT}[i] = \
                 …`, and no `return` — it succeeds when its body ends — or make a list and end \
                 every path with `return xs`",
                f.name
            )));
        }
    }

    // Nested first, so the message names the real problem. Without this the `if b { result n }`
    // program would be reported as "no result statement", which is true of the top level and
    // useless to the author staring at the one they wrote.
    fn nested(body: &[ast::Stmt], fname: &str) -> Result<(), TypeError> {
        for s in body {
            // Every statement is listed: this was an `if let`, which a new block statement
            // would have walked straight past without a compile error (SPEC-for-range §6).
            let blocks = match s {
                ast::Stmt::If { body, other, .. } => vec![body, other],
                ast::Stmt::While { body, .. } | ast::Stmt::For { body, .. } => vec![body],
                ast::Stmt::ResultLen(_)
                | ast::Stmt::ResultSet { .. }
                | ast::Stmt::SetElem { .. }
                | ast::Stmt::Return(_)
                | ast::Stmt::ReturnNothing
                | ast::Stmt::Break
                | ast::Stmt::Fail(_)
                | ast::Stmt::Let { .. }
                | ast::Stmt::Assign { .. }
                | ast::Stmt::Call { .. }
                | ast::Stmt::TryCall { .. }
                | ast::Stmt::LetMany { .. }
                | ast::Stmt::ReturnMany(_) => continue,
            };
            for body in blocks {
                if body.iter().any(|s| matches!(s, ast::Stmt::ResultLen(_))) {
                    return Err(TypeError::new(format!(
                        "function '{fname}': `{RESULT} <n>` must be at the top level of the \
                         function body. Inside an `if` or a loop it may not run, and then the \
                         module writes into the host's buffer without ever checking its capacity"
                    )));
                }
                nested(body, fname)?;
            }
        }
        Ok(())
    }
    nested(&f.body, &f.name)?;

    let tops: Vec<usize> = f
        .body
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s, ast::Stmt::ResultLen(_)))
        .map(|(i, _)| i)
        .collect();

    if !returns_array {
        // A scalar function that says `result n` gets the message from `check_stmt`; nothing
        // to add here. The name stays free for locals (DP-R7).
        return Ok(());
    }

    let at = match tops.as_slice() {
        [] => {
            return Err(TypeError::new(format!(
                "function '{}' returns an array but never declares its length. Add `{RESULT} \
                 <n>` at the top of the body: it is where the host's capacity is checked, and \
                 nothing may be written before it",
                f.name
            )));
        }
        [i] => *i,
        _ => {
            return Err(TypeError::new(format!(
                "function '{}': `{RESULT} <n>` may appear exactly one time. Two lengths mean \
                 two capacity checks and an ambiguous `ml_needed` for the host",
                f.name
            )));
        }
    };

    // Writes before the declaration are writes before the capacity check. Only the top level
    // needs scanning for the "before" half: a write nested inside an `if` earlier in the body
    // is still earlier, so the index comparison is done on the top-level position.
    fn writes_before(body: &[ast::Stmt], upto: usize) -> bool {
        body[..upto].iter().any(|s| match s {
            ast::Stmt::ResultSet { .. } => true,
            ast::Stmt::If { body, other, .. } => {
                writes_before(body, body.len()) || writes_before(other, other.len())
            }
            ast::Stmt::While { body, .. } | ast::Stmt::For { body, .. } => {
                writes_before(body, body.len())
            }
            ast::Stmt::ResultLen(_)
            | ast::Stmt::SetElem { .. }
            | ast::Stmt::Return(_)
            | ast::Stmt::ReturnNothing
            | ast::Stmt::Break
            | ast::Stmt::Fail(_)
            | ast::Stmt::Let { .. }
            | ast::Stmt::Assign { .. }
            | ast::Stmt::Call { .. }
            | ast::Stmt::TryCall { .. }
            | ast::Stmt::LetMany { .. }
            | ast::Stmt::ReturnMany(_) => false,
        })
    }
    if writes_before(&f.body, at) {
        return Err(TypeError::new(format!(
            "function '{}': `{RESULT}[i] = …` appears before `{RESULT} <n>`. The length has to \
             be declared first, because that is where the host's capacity is checked",
            f.name
        )));
    }

    // §2.4b — `fail` and `try` after the declaration would have to unwind a buffer that has
    // already been zero-filled and an `ml_needed` that has already been written.
    fn fails_after(body: &[ast::Stmt]) -> bool {
        body.iter().any(|s| match s {
            ast::Stmt::Fail(_) | ast::Stmt::TryCall { .. } => true,
            ast::Stmt::LetMany { tried, .. } => *tried,
            ast::Stmt::If { body, other, .. } => fails_after(body) || fails_after(other),
            ast::Stmt::While { body, .. } | ast::Stmt::For { body, .. } => fails_after(body),
            ast::Stmt::ResultLen(_)
            | ast::Stmt::ResultSet { .. }
            | ast::Stmt::SetElem { .. }
            | ast::Stmt::Return(_)
            | ast::Stmt::ReturnNothing | ast::Stmt::Break
            | ast::Stmt::ReturnMany(_)
            // Refused wherever it stands, by a message about the call itself; or a `push`, which
            // fails as making a list does, and that is allowed here (SPEC-growing-lists §2.1).
            | ast::Stmt::Call { .. }
            | ast::Stmt::Let { .. }
            | ast::Stmt::Assign { .. } => false,
        })
    }
    if fails_after(&f.body[at + 1..]) {
        return Err(TypeError::new(format!(
            "function '{}': a function may not `fail` or `try` after `{RESULT} <n>`. Declaring \
             the length writes `ml_needed` and clears the host's buffer, so a failure after it \
             cannot leave them untouched the way the protocol promises. Move the check before \
             `{RESULT}`",
            f.name
        )));
    }
    Ok(())
}

fn check_stmt(
    s: &Stmt,
    scope: &mut Scope,
    ret: IrType,
    fname: &str,
    fallible: bool,
    errors: &Scope2,
    sigs: &Sigs,
) -> Result<IrStmt, TypeError> {
    match s {
        // `result <len>` — SPEC-array-return §2.4. WHERE it may appear is a question about the
        // whole body, not about this statement, so `check_result_placement` answers it before
        // any of this runs. Here we only check the pieces: the function returns an array, and
        // the length is an `i32`.
        Stmt::ResultLen(n) => {
            let IrType::Array(_) = ret else {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{RESULT}` is the array this function returns, so it \
                     only exists in a function declared `-> [T]!`. This one returns {}",
                    spelled(fname, sigs)
                )));
            };
            let n = check_expr(n, scope, fname, sigs)?;
            if n.ty != IrType::I32 {
                return Err(TypeError::new(format!(
                    "function '{fname}': the length in `{RESULT} <n>` must be i32, found {} — \
                     it is a count of elements, and there is no implicit conversion",
                    n.ty
                )));
            }
            Ok(IrStmt::ResultLen(n))
        }
        // `result[i] = v` — write one element.
        Stmt::ResultSet { index, value } => {
            let IrType::Array(elem) = ret else {
                // Anywhere else `result` is an ordinary name (DP-R7), and so may be a list's.
                if scope.contains_key(RESULT) {
                    return check_set_elem(RESULT, index, value, scope, fname, sigs);
                }
                return Err(TypeError::new(format!(
                    "function '{fname}': `{RESULT}` is the array this function returns, so it \
                     only exists in a function declared `-> [T]!`. This one returns {}",
                    spelled(fname, sigs)
                )));
            };
            let array = format!("`{RESULT}`");
            let (index, value) = check_element(&array, elem, index, value, scope, fname, sigs)?;
            Ok(IrStmt::ResultSet { index, value })
        }
        Stmt::SetElem { name, index, value } => {
            check_set_elem(name, index, value, scope, fname, sigs)
        }
        Stmt::If { cond, body, other } => {
            let cond = check_if_condition(cond, scope, fname, sigs)?;
            let body = check_block(body, scope, ret, fname, fallible, errors, sigs)?;
            let other = check_block(other, scope, ret, fname, fallible, errors, sigs)?;
            Ok(IrStmt::If { cond, body, other })
        }
        Stmt::While { cond, body } => {
            let cond = check_expr(cond, scope, fname, sigs)?;
            if cond.ty != IrType::Bool {
                return Err(TypeError::new(format!(
                    "function '{fname}': while condition must be bool, found {}",
                    cond.ty
                )));
            }
            // Same block scope as `if`: the body sees the enclosing bindings (so it can assign
            // an outer `let mut` — the point of the slice) and its own locals do not escape.
            let body = check_block(body, scope, ret, fname, fallible, errors, sigs)?;
            Ok(IrStmt::While { cond, body })
        }
        Stmt::Break => Ok(IrStmt::Break),
        Stmt::For {
            var,
            from,
            to,
            body,
        } => {
            // The bounds first, in the scope outside: `i` is not visible in its own range.
            let from = check_expr(from, scope, fname, sigs)?;
            let to = check_expr(to, scope, fname, sigs)?;
            for bound in [&from, &to] {
                if bound.ty != IrType::I32 {
                    return Err(TypeError::new(format!(
                        "function '{fname}': the bounds of a `for` must be i32, found {}",
                        bound.ty
                    )));
                }
            }
            reject_backwards_range(&from, &to, fname)?;
            check_local_name(var, scope, ret, fname, fallible)?;
            let mut inner = scope.clone();
            inner.insert(var.clone(), (IrType::I32, Binding::Loop));
            let body = check_block(body, &inner, ret, fname, fallible, errors, sigs)?;
            Ok(IrStmt::For {
                var: var.clone(),
                from,
                to,
                body,
            })
        }
        Stmt::ReturnNothing => match ret {
            IrType::Nothing => Ok(IrStmt::ReturnNothing),
            IrType::Array(_) => Err(TypeError::new(format!(
                "function '{fname}' returns an array, so `return` needs one: `return xs`, a list \
                 or an array parameter"
            ))),
            IrType::Several => Err(TypeError::new(format!(
                "function '{fname}' returns {}, so `return` needs a value for each: `return {}`",
                spelled(fname, sigs),
                result_names(&sigs[fname])
            ))),
            IrType::Str | IrType::F64 | IrType::Bool | IrType::I32 => Err(TypeError::new(format!(
                "function '{fname}' returns {ret}, so `return` needs a value"
            ))),
        },
        Stmt::Return(e) if ret == IrType::Nothing => {
            let called = match e {
                Expr::Call { name, .. } => Some(name.as_str()),
                Expr::Number(_)
                | Expr::Str(_)
                | Expr::Int(_)
                | Expr::Bool(_)
                | Expr::Var(_)
                | Expr::TryCall { .. }
                | Expr::Unary { .. }
                | Expr::Cast { .. }
                | Expr::Binary { .. }
                | Expr::If { .. }
                | Expr::Index { .. }
                | Expr::NewList { .. }
                | Expr::Part { .. } => None,
            };
            let e = core::slice::from_ref(e);
            Err(returns_from_a_check(e, called, scope, fname, sigs))
        }
        // `check_block` takes every other.
        Stmt::ReturnMany(values) => Err(returns_from_a_check(values, None, scope, fname, sigs)),
        Stmt::TryCall {
            dest: ast::TryDest::Return,
            callee,
            ..
        } if ret == IrType::Nothing => {
            Err(returns_from_a_check(&[], Some(callee), scope, fname, sigs))
        }
        Stmt::Return(e) => {
            if let Expr::Call { name, args } = e {
                if sigs.get(name).is_some_and(|sig| !sig.results.is_empty()) {
                    return check_call_many(None, false, name, args, scope, fname, sigs);
                }
                let text = sigs.get(name).is_some_and(|sig| sig.ret == IrType::Str);
                if text && ret != IrType::Str {
                    return Err(returns_another_type(fname, IrType::Str, sigs));
                }
            }
            // A list that never gets a name. One that has a name is an expression, and what a
            // backend does with it depends on whose it is.
            if matches!(e, Expr::Part { .. } | Expr::NewList { .. })
                || called_positions(e, sigs).is_some()
            {
                let Bound::List(elem, from) = check_bound(e, scope, fname, sigs)? else {
                    unreachable!("a part, a new list and positions are lists");
                };
                if ret != IrType::Array(elem) {
                    return Err(returns_another_type(fname, IrType::Array(elem), sigs));
                }
                return Ok(IrStmt::NewList {
                    to: IrListTo::Return,
                    elem,
                    from,
                });
            }
            let e = if ret == IrType::Str {
                check_text(e, scope, fname, sigs)?
            } else {
                check_expr(e, scope, fname, sigs)?
            };
            if e.ty != ret {
                return Err(returns_another_type(fname, e.ty, sigs));
            }
            // A returned string is either BORROWED (a literal, or a `string` parameter) or
            // BUILT here and now, straight into the caller's buffer.
            //
            // DP-T5 used to allow only the borrowed forms. SPEC-string-concat opens the built
            // form and reopens DP-S2 with it, narrowly: the only bytes the module produces are
            // ASCII `-` and `0`-`9` (DP-K9), which are the same bytes in every encoding this
            // project has left undecided. Borrowed pieces stay opaque and are copied verbatim.
            //
            // `return` is the ONLY position a built string may appear in (DP-K3), and that is
            // enforced where the string could otherwise escape — see `no_built_string` below.
            // The reason is the diagnostic that has always been right: there is nowhere for it
            // to live. Building it here works precisely because the destination already exists.
            let e = if ret == IrType::Str {
                flatten_concat(e)
            } else {
                e
            };
            if ret == IrType::Str
                && !matches!(
                    e.kind,
                    IrExprKind::ConstStr(_)
                        // Borrowed whichever branch gives it ([`check_branch`]).
                        | IrExprKind::If { .. }
                        | IrExprKind::Var { .. }
                        | IrExprKind::Concat(_)
                        // The fourth built form. Like the others it has no value until
                        // `return` writes it into the caller's buffer.
                        | IrExprKind::Fixed { .. }
                        // A span is the third built form (SPEC-string-slice). Like a
                        // concatenation it has no value until `return` copies it into the
                        // caller's buffer, which is why this is the only position it may
                        // appear in — and unlike one, it does not produce any bytes of its
                        // own, so DP-S2 stays exactly as narrow as DP-K9 left it.
                        | IrExprKind::ByteSlice { .. }
                        // And a text function's text, which its callee writes there
                        // (SPEC-text-functions).
                        | IrExprKind::TextCall { .. }
                )
            {
                return Err(TypeError::new(format!(
                    "function '{fname}': a returned string must be a literal, a `string` \
                     parameter, a `{BYTE_SLICE_BUILTIN}` of one, a call to a function that \
                     returns text, or a concatenation of those and `i32 as string`"
                )));
            }
            Ok(IrStmt::Return(e))
        }
        Stmt::Fail(name) => {
            if !fallible {
                return Err(TypeError::new(format!(
                    "function '{fname}': `fail` is only allowed in a fallible function — declare it `-> {}!`",
                    spelled(fname, sigs)
                )));
            }
            match errors.get(name) {
                Some(&code) => Ok(IrStmt::Fail(code)),
                None => Err(TypeError::new(format!(
                    "function '{fname}': unknown error code '{name}' — declare `error {name} = <positive int>`"
                ))),
            }
        }
        Stmt::Assign { name, value } => {
            // The target must exist, be a `let mut`, and keep its type (DP-M2).
            let (ty, binding) = match scope.get(name) {
                Some(&(ty, binding)) => (ty, binding),
                None => {
                    return Err(TypeError::new(format!(
                        "function '{fname}': unknown variable '{name}' — assignment needs a `let mut` local in scope"
                    )))
                }
            };
            match binding {
                Binding::LetMut | Binding::OutParam => {}
                Binding::Let => {
                    return Err(TypeError::new(format!(
                        "function '{fname}': '{name}' is immutable — declare it `let mut {name} = …` to reassign it"
                    )))
                }
                Binding::Received => return Err(changes_a_received_name(fname, name)),
                Binding::Loop => return Err(assigns_the_loop_variable(fname, name)),
                Binding::Param => {
                    return Err(TypeError::new(format!(
                        "function '{fname}': cannot assign to parameter '{name}' — parameters are immutable (D16: an argument is borrowed for the call)"
                    )))
                }
            }
            let value = check_bound(value, scope, fname, sigs)?;
            let found = match &value {
                Bound::List(elem, _) => IrType::Array(*elem),
                Bound::Value(e) => e.ty,
            };
            if found != ty {
                return Err(TypeError::new(format!(
                    "function '{fname}': cannot assign {found} to '{name}' of type {ty} — type mismatch"
                )));
            }
            let value = match value {
                Bound::Value(value) => value,
                Bound::List(elem, from) => {
                    return Ok(IrStmt::NewList {
                        to: IrListTo::Assign(name.clone()),
                        elem,
                        from,
                    })
                }
            };
            // An out-param assignment writes THROUGH a pointer, so it gets its own IR
            // statement — codegen must not be able to emit a plain `name = …` for it.
            Ok(if binding == Binding::OutParam {
                IrStmt::AssignOut {
                    name: name.clone(),
                    value,
                }
            } else {
                IrStmt::Assign {
                    name: name.clone(),
                    value,
                }
            })
        }
        Stmt::TryCall { dest, callee, args } => {
            check_try_call(dest, callee, args, scope, ret, fname, fallible, sigs)
        }
        Stmt::Call { callee, args } => check_call_alone(false, callee, args, scope, fname, sigs),
        Stmt::LetMany {
            names,
            tried,
            callee,
            args,
        } => check_call_many(Some(names), *tried, callee, args, scope, fname, sigs),
        Stmt::Let {
            name,
            value,
            mutable,
        } => {
            // Check the RHS in the CURRENT scope first, so `let x = x` is use-before-def.
            let value = match check_bound(value, scope, fname, sigs)? {
                Bound::Value(value) => value,
                Bound::List(elem, from) => {
                    check_local_name(name, scope, ret, fname, fallible)?;
                    let binding = if *mutable {
                        Binding::LetMut
                    } else {
                        Binding::Let
                    };
                    scope.insert(name.clone(), (IrType::Array(elem), binding));
                    return Ok(IrStmt::NewList {
                        to: IrListTo::Let {
                            name: name.clone(),
                            mutable: *mutable,
                        },
                        elem,
                        from,
                    });
                }
            };
            // A string may be a parameter or a `-> string!` return (SPEC-string-return), but
            // not a local. A parameter is borrowed for the call and a return is copied straight
            // into the host's buffer; who would own a local, no slice has decided.
            if value.ty == IrType::Str {
                return Err(TypeError::new(format!(
                    "function '{fname}': local '{name}' would be a `string`, which is not \
                     supported — a string can be a parameter or what a function returns, and a \
                     list holds i32, f64 or bool. \
                     Compare it in place, or write the whole text in the `return`, where `+` \
                     joins any number of pieces — a piece needed in several places can be a \
                     function of its own, `fn … -> string`"
                )));
            }
            check_local_name(name, scope, ret, fname, fallible)?;
            scope.insert(
                name.clone(),
                (
                    value.ty,
                    if *mutable {
                        Binding::LetMut
                    } else {
                        Binding::Let
                    },
                ),
            );
            Ok(IrStmt::Let {
                name: name.clone(),
                value,
                mutable: *mutable,
            })
        }
    }
}

/// What stands to the right of `let x =` or `x =`, after `return`, or in `return (…)`.
enum Bound {
    /// A list of its own: `[value; length]`, or elements of the array that is named, all or some.
    List(IrArrayElem, IrListFrom),
    Value(IrExpr),
}

impl Bound {
    fn ty(&self) -> IrType {
        match self {
            Bound::List(elem, _) => IrType::Array(*elem),
            Bound::Value(value) => value.ty,
        }
    }

    /// The array this is the whole of.
    fn copied(&self) -> Option<&str> {
        match self {
            Bound::List(_, IrListFrom::Copy(array)) => Some(array),
            Bound::List(
                _,
                IrListFrom::Fill { .. } | IrListFrom::Part { .. } | IrListFrom::Positions { .. },
            )
            | Bound::Value(_) => None,
        }
    }
}

fn check_bound(e: &Expr, scope: &Scope, fname: &str, sigs: &Sigs) -> Result<Bound, TypeError> {
    if let Expr::NewList { value, length } = e {
        let value = check_expr(value, scope, fname, sigs)?;
        let elem = match value.ty {
            IrType::F64 => IrArrayElem::F64,
            IrType::Bool => IrArrayElem::Bool,
            IrType::I32 => IrArrayElem::I32,
            IrType::Str | IrType::Array(_) | IrType::Several | IrType::Nothing => {
                return Err(TypeError::new(format!(
                    "function '{fname}': a list holds i32, f64 or bool, and this value is {}",
                    value.ty
                )));
            }
        };
        let length = check_expr(length, scope, fname, sigs)?;
        if length.ty != IrType::I32 {
            return Err(TypeError::new(format!(
                "function '{fname}': the length of a list must be i32, found {} — it is a count \
                 of elements, and there is no implicit conversion",
                length.ty
            )));
        }
        return Ok(Bound::List(elem, IrListFrom::Fill { value, length }));
    }
    if let Expr::Part { name, from, to } = e {
        let (elem, from) = check_part(name, from, to, scope, fname, sigs)?;
        return Ok(Bound::List(elem, from));
    }
    if let Some((name, descending, args)) = called_positions(e, sigs) {
        let keys = check_keys(name, args, scope, fname)?;
        return Ok(Bound::List(
            IrArrayElem::I32,
            IrListFrom::Positions { keys, descending },
        ));
    }
    let value = check_expr(e, scope, fname, sigs)?;
    let IrType::Array(elem) = value.ty else {
        return Ok(Bound::Value(value));
    };
    let IrExprKind::Var(array) = value.kind else {
        unreachable!("no expression but a name is an array: {:?}", value.kind);
    };
    Ok(Bound::List(elem, IrListFrom::Copy(array)))
}

/// A call to one of the two built-ins that give positions, and not to a function of this file
/// with that name: which, whether it runs from the largest, and what it is given.
fn called_positions<'a>(e: &'a Expr, sigs: &Sigs) -> Option<(&'a str, bool, &'a [Expr])> {
    let Expr::Call { name, args } = e else {
        return None;
    };
    let descending = positions_run_down(name).filter(|_| !sigs.contains_key(name))?;
    Some((name, descending, args))
}

/// What `positions_desc` and `positions_asc` are given: one name or more, each of an array of
/// numbers. Which lengths they have is known at run time.
fn check_keys(
    callee: &str,
    args: &[Expr],
    scope: &Scope,
    fname: &str,
) -> Result<Vec<(String, IrArrayElem)>, TypeError> {
    let refuse = |why: String| Err(TypeError::new(format!("function '{fname}': {why}")));
    if args.is_empty() {
        return refuse(format!(
            "`{callee}` takes at least one list — `{callee}(xs)`, or `{callee}(xs, ys)`, where \
             `ys` decides between elements of `xs` that are equal"
        ));
    }
    let mut keys = Vec::with_capacity(args.len());
    for arg in args {
        let Expr::Var(name) = arg else {
            return refuse(format!(
                "`{callee}` takes the name of each list, of [i32] or [f64] — give a list that is \
                 made here a name first, with `let xs = …`"
            ));
        };
        let elem = match scope.get(name) {
            Some((IrType::Array(elem @ (IrArrayElem::I32 | IrArrayElem::F64)), _)) => *elem,
            Some((ty, _)) => {
                return refuse(format!(
                    "'{name}' is {ty}, and `{callee}` orders the elements of a list of [i32] or \
                     [f64]"
                ))
            }
            None => array_to_read(name, scope, fname)?,
        };
        keys.push((name.clone(), elem));
    }
    Ok(keys)
}

/// The element type of the array `name`, for reading an element of it or a part.
fn array_to_read(name: &str, scope: &Scope, fname: &str) -> Result<IrArrayElem, TypeError> {
    // `result[i]` on the READ side. The statement form `result[i] = v` is parsed
    // before it ever reaches an expression, so arriving here means the author read
    // it -- same answer as reading `result` bare, and it has to be given here too
    // because the index path does its own name lookup.
    //
    // Only when nothing in scope has the name: an array function refuses to declare it,
    // and anywhere else `result` is an ordinary name (DP-R7).
    if name == RESULT && !scope.contains_key(name) {
        return Err(TypeError::new(format!(
            "function '{fname}': `{RESULT}` is write-only -- it is the host's buffer, \
             and the module never reads it back. Keep the value in a local if you \
             need it"
        )));
    }
    let Some((ty, _binding)) = scope.get(name) else {
        return Err(TypeError::new(format!(
            "function '{fname}': unknown name '{name}'"
        )));
    };
    if *ty == IrType::Str {
        return Err(TypeError::new(format!(
            "function '{fname}': '{name}' is a string, and `[ ]` reads array elements — \
             take bytes out of a string with `{BYTE_SLICE_BUILTIN}({name}, from, to)`, \
             as in `{BYTE_SLICE_BUILTIN}({name}, i, i + 1) == \"0\"`. The bytes can be \
             compared or returned, not kept in a local"
        )));
    }
    let IrType::Array(elem) = *ty else {
        return Err(TypeError::new(format!(
            "function '{fname}': '{name}' is {ty}, not an array — only an array \
             can be indexed"
        )));
    };
    Ok(elem)
}

/// `<name>[<from>..<to>]`, where one may stand (SPEC-growing-lists §2.2).
fn check_part(
    name: &str,
    from: &Expr,
    to: &Expr,
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<(IrArrayElem, IrListFrom), TypeError> {
    let elem = array_to_read(name, scope, fname)?;
    let end = |e: &Expr, which: &str| {
        let e = check_expr(e, scope, fname, sigs)?;
        if e.ty != IrType::I32 {
            return Err(TypeError::new(format!(
                "function '{fname}': the {which} of a part of '{name}' must be i32, found {} — \
                 it counts elements, and there is no implicit conversion",
                e.ty
            )));
        }
        Ok(e)
    };
    let (from, to) = (end(from, "start")?, end(to, "end")?);
    reject_impossible_part(name, &from, &to, fname)?;
    let array = name.to_string();
    Ok((elem, IrListFrom::Part { array, from, to }))
}

/// The literal half of the range of a part, as for `byte_slice`: a negative start, and an end
/// before the start. The rest is [`crate::abi::ML_ST_INDEX_OUT_OF_RANGE`] at run time.
fn reject_impossible_part(
    name: &str,
    from: &IrExpr,
    to: &IrExpr,
    fname: &str,
) -> Result<(), TypeError> {
    let Some(f) = i32_literal(from) else {
        return Ok(());
    };
    if f < 0 {
        return Err(TypeError::new(format!(
            "function '{fname}': the part of '{name}' has a negative start ({f}) — indices count \
             elements from the front"
        )));
    }
    let Some(t) = i32_literal(to).filter(|t| *t < f) else {
        return Ok(());
    };
    let hint = if t < 0 {
        format!(
            ". To leave out the last {}, write `{name}[{f}..len({name}) - {}]`",
            t.unsigned_abs(),
            t.unsigned_abs()
        )
    } else {
        // An end past the largest i32 is one no source can spell.
        f.checked_add(t).map_or(String::new(), |end| {
            format!(". For {t} elements starting at {f}, write `{name}[{f}..{end}]`")
        })
    };
    Err(TypeError::new(format!(
        "function '{fname}': `{name}[{f}..{t}]` runs backwards — the second number is the END of \
         the part, not a length{hint}"
    )))
}

/// `<name>[<index>] = <value>` (SPEC-module-lists §2.2).
fn check_set_elem(
    name: &str,
    index: &Expr,
    value: &Expr,
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<IrStmt, TypeError> {
    let refuse = |why: String| Err(TypeError::new(format!("function '{fname}': {why}")));
    let Some(&(ty, binding)) = scope.get(name) else {
        return refuse(format!(
            "unknown name '{name}' — an element is written into a list, which is made with \
             `let mut {name} = [value; length]`"
        ));
    };
    if ty == IrType::Str {
        return refuse(format!(
            "'{name}' is a string, and its bytes cannot be changed — `[ ] =` writes an element of \
             a list"
        ));
    }
    let IrType::Array(elem) = ty else {
        return refuse(format!(
            "'{name}' is {ty}, not a list — `[ ] =` writes an element of a list"
        ));
    };
    match binding {
        Binding::LetMut => {}
        Binding::Let => {
            return refuse(format!(
                "the list '{name}' is immutable — declare it `let mut {name} = …` to write its \
                 elements"
            ))
        }
        Binding::Received => return Err(changes_a_received_name(fname, name)),
        Binding::Param => {
            let copy = if name == "left" { "mine" } else { "left" };
            return refuse(format!(
                "'{name}' is an array parameter, which is READ-ONLY — it is borrowed for the call \
                 (D16). Copy it and write into the copy: `let mut {copy} = {name}`, then \
                 `{copy}[…] = …`"
            ));
        }
        Binding::OutParam | Binding::Loop => unreachable!("neither is ever an array"),
    }
    let (index, value) =
        check_element(&format!("'{name}'"), elem, index, value, scope, fname, sigs)?;
    Ok(IrStmt::SetElem {
        name: name.to_string(),
        index,
        value,
    })
}

/// `push(<list>, <value>)` (SPEC-growing-lists §2.1).
fn check_push(args: &[Expr], scope: &Scope, fname: &str, sigs: &Sigs) -> Result<IrStmt, TypeError> {
    let refuse = |why: String| Err(TypeError::new(format!("function '{fname}': {why}")));
    let form = format!("`{PUSH_BUILTIN}(xs, value)`");
    let [list, value] = args else {
        return refuse(format!(
            "`{PUSH_BUILTIN}` takes a list and one value, {form}, found {}",
            args.len()
        ));
    };
    let Expr::Var(name) = list else {
        return refuse(format!(
            "`{PUSH_BUILTIN}` takes the name of a list, and it comes first: {form}"
        ));
    };
    let Some(&(ty, binding)) = scope.get(name) else {
        return refuse(format!(
            "unknown name '{name}' — `{PUSH_BUILTIN}` adds to a list, and an empty one is made \
             with `let mut {name} = [0; 0]`, where the first `0` is a value of the type it holds"
        ));
    };
    let IrType::Array(elem) = ty else {
        return refuse(format!(
            "'{name}' is {ty}, not a list — the list comes first: {form}"
        ));
    };
    match binding {
        Binding::LetMut => {}
        Binding::Let => {
            return refuse(format!(
                "the list '{name}' is immutable — declare it `let mut {name} = …` to add to it"
            ))
        }
        Binding::Received => return Err(changes_a_received_name(fname, name)),
        Binding::Param => {
            let copy = if name == "left" { "mine" } else { "left" };
            return refuse(format!(
                "'{name}' is an array parameter, which is READ-ONLY — it is borrowed for the call \
                 (D16). Copy it and add to the copy: `let mut {copy} = {name}`, then \
                 `{PUSH_BUILTIN}({copy}, …)`"
            ));
        }
        Binding::OutParam | Binding::Loop => unreachable!("neither is ever an array"),
    }
    let value = check_expr(value, scope, fname, sigs)?;
    let want = elem.scalar();
    if value.ty != want {
        let why = if matches!(value.ty, IrType::Array(_)) {
            format!("`{PUSH_BUILTIN}` adds one element, so an array takes a loop")
        } else {
            "There is no implicit conversion".to_string()
        };
        return refuse(format!(
            "'{name}' has elements of type {want}, but this adds {}. {why}",
            value.ty
        ));
    }
    Ok(IrStmt::Push {
        name: name.clone(),
        value,
    })
}

/// The index and the value of a write into `array`, which has elements of type `elem`.
fn check_element(
    array: &str,
    elem: IrArrayElem,
    index: &Expr,
    value: &Expr,
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<(IrExpr, IrExpr), TypeError> {
    let index = check_expr(index, scope, fname, sigs)?;
    if index.ty != IrType::I32 {
        return Err(TypeError::new(format!(
            "function '{fname}': an array index must be i32, found {} — there is no \
             implicit conversion (write `{} as i32` if that is what you mean)",
            index.ty, index.ty
        )));
    }
    reject_negative_index(&index, fname)?;
    let value = check_expr(value, scope, fname, sigs)?;
    let want = elem.scalar();
    if value.ty != want {
        return Err(TypeError::new(format!(
            "function '{fname}': {array} has elements of type {want}, but this \
             writes {}. There is no implicit conversion",
            value.ty
        )));
    }
    Ok((index, value))
}

/// Everything a new local's NAME owes, for all three forms that bind one: `let`, `let … = try`
/// and `for`. One function, because each form that had its own copy missed a rule at first — the
/// try-let shadowed a parameter, and the `for` prototype accepted `match` and failed inside the
/// generated Rust. The one rule not here is the constant's (DP-K6): constants are gone by the
/// time a scope exists, so `fold_block` holds it.
///
/// A local is emitted raw into the generated module and appears in no binding — measured as
/// zero occurrences in the `.h` and the `.pas` (STATUS §4-2).
fn check_local_name(
    name: &str,
    scope: &Scope,
    ret: IrType,
    fname: &str,
    fallible: bool,
) -> Result<(), TypeError> {
    let targets =
        crate::reserved::reserving_targets_in(name, crate::reserved::NameScope::GeneratedModule);
    if !targets.is_empty() {
        return Err(TypeError::new(format!(
            "function '{fname}': local '{name}' is a reserved word in {} — rename it",
            targets.join(", ")
        )));
    }
    // Same reason as for parameters: a local shares the emitted scope with codegen's own
    // bindings, and Rust shadowing is silent.
    if let Some(prefix) = crate::reserved::generated_prefix(name) {
        return Err(TypeError::new(format!(
            "function '{fname}': local '{name}' starts with `{prefix}`, which the compiler \
             generates into the same scope — {}. Rename it.",
            crate::reserved::generated_prefix_reason(prefix)
        )));
    }
    reject_generated_item("local", name, fname)?;
    reject_owned_local_name(name, scope, ret, fname)?;
    // In a fallible fn, `out_value` names the synthesized D17 out-param.
    if fallible && name == "out_value" {
        return Err(TypeError::new(format!(
            "function '{fname}': local 'out_value' is reserved in a fallible function (it names \
             the D17 out-param) — rename it"
        )));
    }
    // No redeclaration or shadowing (DP-L2): the name must not already be in scope.
    if scope.contains_key(name) {
        return Err(TypeError::new(format!(
            "function '{fname}': '{name}' is already in scope — no redeclaration or shadowing"
        )));
    }
    Ok(())
}

/// A change to a name from `let (…) = f(…)`: an assignment, a written element or a `push`.
fn changes_a_received_name(fname: &str, name: &str) -> TypeError {
    let copy = if name == "mine" { "left" } else { "mine" };
    TypeError::new(format!(
        "function '{fname}': '{name}' was received by `let (…)`, and a received name is immutable \
         — copy it and change the copy: `let mut {copy} = {name}`"
    ))
}

fn assigns_the_loop_variable(fname: &str, name: &str) -> TypeError {
    TypeError::new(format!(
        "function '{fname}': cannot assign to '{name}' — the `for` loop moves its variable \
         itself. To move a counter by hand, use `while`"
    ))
}

/// A range the compiler can see runs backwards (SPEC-for-range DP-J5). It would be legal and
/// run zero times, which for the author who meant to count down is a silent wrong answer.
///
/// Two cases: both bounds are known and `from > to`; or only the end is known and it is 0 or
/// less, which is `n..0`. Equal bounds are fine — `0..TIERS` with `TIERS` set to 0 is a setting.
/// Constants are literals by now, so they count as known.
fn reject_backwards_range(from: &IrExpr, to: &IrExpr, fname: &str) -> Result<(), TypeError> {
    let Some(end) = i32_literal(to) else {
        return Ok(());
    };
    let what = match i32_literal(from) {
        Some(start) if start <= end => return Ok(()),
        Some(start) => {
            format!("the range `{start}..{end}` runs backwards, so the loop would run zero times")
        }
        None if end > 0 => return Ok(()),
        None => {
            let range = if let IrExprKind::Var(name) = &from.kind {
                format!("the range `{name}..{end}`")
            } else {
                "the range".to_string()
            };
            format!(
                "{range} ends at {end}, so from any start above that it runs backwards and the \
                 loop does nothing"
            )
        }
    };
    Err(TypeError::new(format!(
        "function '{fname}': {what} — `for` only counts up. To count down, use `while`"
    )))
}

/// A parameter or local may not take a name the generated Rust already has as an item — the
/// list and the measurement behind it are in [`crate::reserved::generated_item`].
fn reject_generated_item(kind: &str, name: &str, fname: &str) -> Result<(), TypeError> {
    match crate::reserved::generated_item(name) {
        Some(what) => Err(TypeError::new(format!(
            "function '{fname}': {kind} '{name}' is a name the generated code already uses — \
             {what}. Rename it."
        ))),
        None => Ok(()),
    }
}

/// The names a local may not take because codegen or the language already owns them in
/// this function. A local may not be called `<array>_len` while `<array>` is an array parameter: codegen
/// emits the bounds check and `len` as that bare name, so the local would stand in for the
/// length the host passed (SPEC-array-input DP-A2). Exact case — the name lands in Rust.
fn reject_owned_local_name(
    name: &str,
    scope: &Scope,
    ret: IrType,
    fname: &str,
) -> Result<(), TypeError> {
    // DP-R7: inside a `-> [T]!` function `result` names the buffer being returned.
    if name == RESULT && matches!(ret, IrType::Array(_)) {
        return Err(local_result_is_taken(fname));
    }
    let Some(array) = name.strip_suffix("_len") else {
        return Ok(());
    };
    // A list's length has no such name: it belongs to the compiler's own (SPEC-module-lists,
    // acceptance K).
    if !matches!(scope.get(array), Some((IrType::Array(_), Binding::Param))) {
        return Ok(());
    }
    Err(TypeError::new(format!(
        "function '{fname}': local '{name}' is the name the compiler gives the length of the \
         array parameter '{array}' — a local of that name would replace the length the host \
         passed. Rename it"
    )))
}

/// Collapse a `string` `+` tree into one flat, source-ordered [`IrExprKind::Concat`].
///
/// Anything that is not a string `+` is returned untouched — in particular a lone literal or
/// parameter keeps the #92 shape exactly, so the existing lowering is not disturbed.
///
/// Flat matters: codegen has to sum the piece lengths before writing a byte (Q12), and a sum
/// over a list needs no recursion in the emitted module.
fn flatten_concat(e: IrExpr) -> IrExpr {
    fn is_concat(e: &IrExpr) -> bool {
        e.ty == IrType::Str
            && matches!(
                e.kind,
                IrExprKind::Binary {
                    op: IrBinOp::Add,
                    ..
                }
            )
    }
    fn collect(e: IrExpr, out: &mut Vec<IrExpr>) {
        if is_concat(&e) {
            let IrExprKind::Binary { lhs, rhs, .. } = e.kind else {
                unreachable!("is_concat just matched Binary");
            };
            collect(*lhs, out);
            collect(*rhs, out);
        } else {
            out.push(e);
        }
    }
    // A lone `n as string` is a built string too — one piece, produced by the module rather
    // than borrowed. It takes the same append path, so it becomes a one-piece list rather
    // than a special case in codegen.
    if !is_concat(&e) {
        if matches!(e.kind, IrExprKind::Cast { .. }) && e.ty == IrType::Str {
            return IrExpr {
                ty: IrType::Str,
                kind: IrExprKind::Concat(vec![e]),
            };
        }
        return e;
    }
    let mut pieces = Vec::new();
    collect(e, &mut pieces);
    IrExpr {
        ty: IrType::Str,
        kind: IrExprKind::Concat(pieces),
    }
}

/// Is this a string the module BUILDS, as opposed to one it borrows?
///
/// A built string exists only while it is being written into the caller's buffer, so it may
/// appear in exactly one place: the `return` of a `-> string!` function (DP-K3). Everywhere
/// else it would need somewhere to live, and no text has one.
///
/// **Exhaustive `match`, not a `matches!` list.** This is the worst place in the crate to
/// answer a question by omission: a new string-producing kind that falls through reads as
/// "borrowed", and a borrowed string is passed along as a pointer to bytes the module never
/// wrote. The `wildcard_enum_match_arm` deny added in #170 does not see `matches!`, so the
/// compiler is only made to ask by spelling the arms out.
fn is_built_string(e: &IrExpr) -> bool {
    if e.ty != IrType::Str {
        return false;
    }
    match &e.kind {
        // Pieces appended into the caller's buffer, and the digits of `n as string` — both
        // are bytes this module produces.
        IrExprKind::Concat(_) | IrExprKind::Cast { .. } => true,
        // Bytes the callee appends there. No pointer to them is ever handed back.
        IrExprKind::TextCall { .. } => true,
        // Digits this module renders, exactly like `n as string`: they exist only while they
        // are written into the caller's buffer.
        IrExprKind::Fixed { .. } => true,
        // A span is bytes COPIED into the caller's buffer at `return`, not a pointer into the
        // borrowed string: there is no NUL at `to`, so handing `s + from` to anything that
        // expects a C string would read past the span. The SPEC calls this the slice's
        // memory-safety half (§2.6), and the reason it is spelled out here rather than
        // inherited is that `byte_len` answered this question wrong one slice ago and
        // `byte_len(x as string)` compiled to a `.dll`.
        IrExprKind::ByteSlice { .. } => true,
        // Unreachable behind the `e.ty != Str` guard above — an array element is a scalar and
        // a length is an i32 — but spelled out rather than lumped into the `false` list, so a
        // string-shaped array would have to answer this question instead of inheriting `no`.
        IrExprKind::Index { .. } | IrExprKind::Len { .. } => false,
        // Also unreachable behind the guard (`byte_len` is an i32), and also spelled out
        // rather than inherited: it READS borrowed bytes and produces none.
        IrExprKind::ByteLen(_) => false,
        // One of two borrowed strings: [`check_branch`] refuses a built one in either.
        IrExprKind::If { .. } => false,
        IrExprKind::Binary { op, .. } => match op {
            // `a + b` on strings is concatenation before `flatten_concat` rewrites it.
            IrBinOp::Add => true,
            // The comparisons yield `bool`, so `e.ty == Str` already excludes them; the rest
            // are numeric. None of them can produce string bytes.
            IrBinOp::Sub
            | IrBinOp::Mul
            | IrBinOp::Div
            | IrBinOp::Rem
            | IrBinOp::Lt
            | IrBinOp::Gt
            | IrBinOp::Le
            | IrBinOp::Ge
            | IrBinOp::Eq
            | IrBinOp::Ne
            | IrBinOp::And
            | IrBinOp::Or
            | IrBinOp::Min
            | IrBinOp::Max => false,
        },
        // A literal and a `string` parameter/local are bytes the module BORROWS — from its
        // own image or from the host — so they outlive the call and need no buffer. (`Call` is
        // never `Str`: a call that returns text is a `TextCall`.)
        IrExprKind::ConstStr(_)
        | IrExprKind::Var(_)
        | IrExprKind::Call { .. }
        | IrExprKind::ConstF64(_)
        | IrExprKind::ConstI32(_)
        | IrExprKind::ConstBool(_)
        | IrExprKind::Unary { .. } => false,
    }
}

/// Refuse a built string outside `return`, naming the position so the message is actionable.
/// The `i32` this expression is, if it is one written in the source.
///
/// **`-1` is NOT a `ConstI32`.** The parser builds a unary negation of `1`, and the emitted
/// Rust says `(1i32).wrapping_neg()`. Measured, not assumed: the first version of the span
/// check matched only `ConstI32`, so `byte_slice(s, -1, 2)` compiled and the whole mitigation
/// fell through to run time. One folded negation is the difference between a diagnostic and a
/// status — and the same blind spot was already sitting one slice over in array indexing.
///
/// **The boundary stops here on purpose.** `xs[0 - 1]` is arithmetic and is not folded: the
/// line between "refused while compiling" and "reported as a status" has to be somewhere an
/// author can predict without knowing what the compiler happens to constant-fold.
///
/// Written as two `if let`s rather than a match with a wildcard: this file's rule is that a
/// new variant must ANSWER every match, and that rule is right for the walkers — but "is this
/// a literal?" has one correct default for anything added later, which is `no`.
fn i32_literal(e: &IrExpr) -> Option<i32> {
    if let IrExprKind::ConstI32(n) = &e.kind {
        return Some(*n);
    }
    if let IrExprKind::Unary {
        op: IrUnOp::Neg,
        operand,
    } = &e.kind
    {
        return i32_literal(operand).map(i32::wrapping_neg);
    }
    None
}

/// **A negative literal index is out of range for every array, so it is refused here.**
///
/// Only the negative half. `xs[99]` depends on the length the host supplies and stays a
/// run-time question, exactly as `byte_slice`'s `to > byte_len(s)` does — the compiler knows
/// the sign of a literal and nothing about the host's array.
///
/// This compiled until 2026-09-13 and failed at run time with `ML_ST_INDEX_OUT_OF_RANGE`:
/// safe, but a diagnostic demoted to a status for something fully known while compiling. The
/// string-slice slice added the same check for `byte_slice(s, -1, …)` first; the blind spot
/// here was older, and both now read `i32_literal` so they cannot drift apart.
///
/// **The rule is about an INDEX, not about negative numbers.** `result -1` — a negative
/// declared LENGTH — stays legal and means an empty result, because `SPEC-array-return` §5.2-3
/// decided exactly that ("`cap` 규칙과 같게 `0`으로 본다"). A length is a quantity that can
/// honestly be computed as zero or less; an index addresses nothing at any length. Measured
/// before this check was written, so the decision was not reversed by accident.
///
/// # This is a DIAGNOSTIC, not a safety mechanism
///
/// It sees one spelling. Both of these compile today and are meant to (measured):
///
/// ```text
/// xs[-1 as i32]          // a Cast, which `i32_literal` deliberately does not look through
/// let i = -1  xs[i]      // a local, which would need constant propagation
/// ```
///
/// Looking through either would make the line between "refused here" and "reported as a
/// status" depend on how far the compiler happens to propagate, which is precisely what an
/// author cannot predict. **So the bounds check in `codegen.rs` stays the thing that makes
/// this safe** — `if __i < 0 || __i >= {array}_len`. Nothing here licenses removing it, and
/// a future "typeck already refuses negatives" shortcut would turn these two spellings into
/// writes past the host's buffer. Review named that risk; it is written down rather than
/// widened.
fn reject_negative_index(index: &IrExpr, fname: &str) -> Result<(), TypeError> {
    if let Some(i) = i32_literal(index) {
        if i < 0 {
            return Err(TypeError::new(format!(
                "function '{fname}': the index {i} is negative, so it is out of range for \
                 every array — indices count elements from the front. This used to compile \
                 and fail at run time with ML_ST_INDEX_OUT_OF_RANGE ({})",
                crate::abi::ML_ST_INDEX_OUT_OF_RANGE
            )));
        }
    }
    Ok(())
}

/// Is this expression a span — `byte_slice(s, from, to)`?
///
/// Its own predicate rather than an inline `matches!`, because the comparison arm asks the
/// question three times and the answer decides three different things: whether the built-string
/// rule applies, whether the enclosing function must be fallible, and whether this is the
/// span-to-span case DP-C5 leaves out.
fn is_span(e: &IrExpr) -> bool {
    matches!(e.kind, IrExprKind::ByteSlice { .. })
}

fn reject_built_string(e: &IrExpr, fname: &str, position: &str) -> Result<(), TypeError> {
    if is_built_string(e) {
        return Err(TypeError::new(format!(
            "function '{fname}': a built string cannot be used {position} — a concatenation or \
             `i32 as string` exists only while it is written \
             into the caller's buffer, which happens at `return`"
        )));
    }
    Ok(())
}

/// The condition of an `if`, whether it is a statement or gives a value.
fn check_if_condition(
    cond: &Expr,
    scope: &Scope,
    fname: &str,
    sigs: &Sigs,
) -> Result<IrExpr, TypeError> {
    let cond = check_expr(cond, scope, fname, sigs)?;
    if cond.ty != IrType::Bool {
        return Err(TypeError::new(format!(
            "function '{fname}': if condition must be bool, found {}",
            cond.ty
        )));
    }
    Ok(cond)
}

/// One branch of an `if` that gives a value: a number, a bool, or a whole string. What is not a
/// value of its own — a call that can fail, an array, a text still to be built — belongs in the
/// statement, which can assign or return it (SPEC-else-min-max §2.2).
fn check_branch(e: &Expr, scope: &Scope, fname: &str, sigs: &Sigs) -> Result<IrExpr, TypeError> {
    let refused = |what: &str| {
        Err(TypeError::new(format!(
            "function '{fname}': a branch of an `if` that gives a value cannot hold {what}. Use \
             the statement, and assign or `return` in each branch: `if c {{ … }} else {{ … }}`"
        )))
    };
    const BUILT: &str = "a string that is built (`+`, `as string`, `byte_slice`, `fixed`, \
                         `grouped`, a call to a function that returns text)";
    if let Expr::Call { name, .. } | Expr::TryCall { name, .. } = e {
        if let Some(sig) = sigs.get(name) {
            if matches!(e, Expr::TryCall { .. }) && sig.fallible && sig.ret != IrType::Nothing {
                return refused("a call with `try`");
            }
            if sig.ret == IrType::Str {
                return refused(BUILT);
            }
        }
    }
    if let Some((name, _, args)) = called_positions(e, sigs) {
        check_keys(name, args, scope, fname)?;
        return refused("an array");
    }
    match e {
        Expr::NewList { .. } => return refused("an array"),
        // Of a string, or of nothing at all, it is another mistake.
        Expr::Part { name, .. } => {
            array_to_read(name, scope, fname)?;
            return refused("an array");
        }
        Expr::Number(_)
        | Expr::Str(_)
        | Expr::Int(_)
        | Expr::Bool(_)
        | Expr::Var(_)
        | Expr::Call { .. }
        | Expr::TryCall { .. }
        | Expr::Unary { .. }
        | Expr::Cast { .. }
        | Expr::Binary { .. }
        | Expr::If { .. }
        | Expr::Index { .. } => {}
    }
    let e = check_expr(e, scope, fname, sigs)?;
    if matches!(e.ty, IrType::Array(_)) {
        return refused("an array");
    }
    if is_built_string(&e) {
        return refused(BUILT);
    }
    Ok(e)
}

fn check_expr(e: &Expr, scope: &Scope, fname: &str, sigs: &Sigs) -> Result<IrExpr, TypeError> {
    match e {
        Expr::If { cond, then, other } => {
            let cond = check_if_condition(cond, scope, fname, sigs)?;
            let then = check_branch(then, scope, fname, sigs)?;
            let other = check_branch(other, scope, fname, sigs)?;
            if then.ty != other.ty {
                let numbers = [then.ty, other.ty];
                let hint = if numbers.contains(&IrType::I32) && numbers.contains(&IrType::F64) {
                    " — there is no implicit conversion, so add `as f64` to the i32"
                } else {
                    ""
                };
                return Err(TypeError::new(format!(
                    "function '{fname}': the branches of an `if` that gives a value have one \
                     type, found {} and {}{hint}",
                    then.ty, other.ty
                )));
            }
            Ok(IrExpr {
                ty: then.ty,
                kind: IrExprKind::If {
                    cond: Box::new(cond),
                    then: Box::new(then),
                    other: Box::new(other),
                },
            })
        }
        Expr::Number(n) => Ok(IrExpr {
            ty: IrType::F64,
            kind: IrExprKind::ConstF64(*n),
        }),
        // The lexer already guaranteed ASCII and no escapes (SPEC-string-input DP-S4), so the bytes reaching
        // codegen are exactly what the author typed.
        Expr::Str(s) => Ok(IrExpr {
            ty: IrType::Str,
            kind: IrExprKind::ConstStr(s.clone()),
        }),
        Expr::Int(n) => {
            // The only integer type is i32; the literal must fit.
            if *n < i32::MIN as i64 || *n > i32::MAX as i64 {
                return Err(TypeError::new(format!(
                    "function '{fname}': integer literal {n} does not fit in i32"
                )));
            }
            Ok(IrExpr {
                ty: IrType::I32,
                kind: IrExprKind::ConstI32(*n as i32),
            })
        }
        Expr::Bool(b) => Ok(IrExpr {
            ty: IrType::Bool,
            kind: IrExprKind::ConstBool(*b),
        }),
        Expr::Var(name) => match scope.get(name) {
            // DP-O4: an `out` parameter is write-only. The host passes the address of one of
            // its own variables, and nothing says that variable was initialised — so reading
            // it here would read whatever the host happened to have on its stack.
            Some(&(_, Binding::OutParam)) => Err(TypeError::new(format!(
                "function '{fname}': cannot read `out` parameter '{name}' — it is write-only, \
                 because the host may pass the address of an uninitialised variable. Take a \
                 separate input parameter if you need the value."
            ))),
            Some(&(ty, _)) => Ok(IrExpr {
                ty,
                kind: IrExprKind::Var(name.clone()),
            }),
            // `result` reaching a variable lookup means the author tried to READ it. Saying
            // "unknown variable" would be true and useless: the name exists here, it is just
            // write-only, for the same reason an `out` parameter is -- it is the host's
            // buffer, and the module has no business reading what the host left in it.
            None if name == RESULT => Err(TypeError::new(format!(
                "function '{fname}': `{RESULT}` is write-only -- it is the host's buffer, and \
                 the module never reads it back. Keep the value in a local if you need it"
            ))),
            None if name == "_" => Err(TypeError::new(format!(
                "function '{fname}': `_` cannot be read — it says that a result is not used. \
                 Give the result a name where it is received"
            ))),
            // Here and not in the parser: a constant may have this name.
            None if name == "break" => Err(TypeError::new(format!(
                "function '{fname}': `break` is a statement and has no value. Each branch of an \
                 `if` that gives a value holds one expression — to end the loop in one of them, \
                 use an `if` statement with an `else`: `if c {{ break }} else {{ … }}`"
            ))),
            None => Err(TypeError::new(format!(
                "function '{fname}': unknown variable '{name}'"
            ))),
        },
        // `xs[i]` — read one element (SPEC-array-input 2.3). The bounds check is codegen's;
        // what is decided here is that `xs` IS an array, that the index is an i32, and (in a
        // later pass, because this one cannot see the signature) that the enclosing function
        // is fallible so the check has somewhere to fail to.
        Expr::Index { name, index } => {
            let elem = array_to_read(name, scope, fname)?;
            let index = check_expr(index, scope, fname, sigs)?;
            if index.ty != IrType::I32 {
                return Err(TypeError::new(format!(
                    "function '{fname}': an array index must be i32, found {} — there is no \
                     implicit conversion (write `{} as i32` if that is what you mean)",
                    index.ty, index.ty
                )));
            }
            reject_negative_index(&index, fname)?;
            Ok(IrExpr {
                ty: elem.scalar(),
                kind: IrExprKind::Index {
                    array: name.clone(),
                    index: Box::new(index),
                },
            })
        }
        // Everything to the right of `let xs =` or `xs =`, or after `return`, is `check_bound`'s,
        // so one that gets here is a part of something else.
        Expr::NewList { .. } => Err(TypeError::new(format!(
            "function '{fname}': a new list `[value; length]` stands alone after `return`, \
             `let xs =` or `xs =` — give it a name first, and use the name here"
        ))),
        // And so is a part.
        Expr::Part { name, .. } => {
            array_to_read(name, scope, fname)?;
            Err(TypeError::new(format!(
                "function '{fname}': `{name}[from..to]` is a list of its own, and stands alone \
                 after `return`, `let xs =` or `xs =` — give it a name first, and use the name \
                 here"
            )))
        }
        Expr::Call { name, args } if name == LEN_BUILTIN => {
            // Polymorphic in the element type, so it cannot be a `Sig`; intercepted here.
            if args.len() != 1 {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{LEN_BUILTIN}` takes exactly one array argument, \
                     found {}",
                    args.len()
                )));
            }
            let arg = check_expr(&args[0], scope, fname, sigs)?;
            if arg.ty == IrType::Str {
                // Names the other builtin, because DP-L4 chose two names precisely so the
                // unit is visible — a diagnostic that only says "wrong type" would leave the
                // author to guess, and the guess ("length must be `len`") is the one this
                // slice is trying to prevent.
                return Err(TypeError::new(format!(
                    "function '{fname}': `{LEN_BUILTIN}` takes an array, found string — use \
                     `{BYTE_LEN_BUILTIN}(s)` for a string. The units differ: `{LEN_BUILTIN}` \
                     counts ELEMENTS, `{BYTE_LEN_BUILTIN}` counts BYTES up to the NUL"
                )));
            }
            if !matches!(arg.ty, IrType::Array(_)) {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{LEN_BUILTIN}` takes an array, found {} — it counts \
                     the elements",
                    arg.ty
                )));
            }
            let IrExprKind::Var(array) = arg.kind else {
                unreachable!("no expression but a name is an array: {:?}", arg.kind);
            };
            Ok(IrExpr {
                ty: IrType::I32,
                kind: IrExprKind::Len { array },
            })
        }
        Expr::Call { name, args } if name == BYTE_LEN_BUILTIN => {
            // Intercepted here for the same reason `len` is: it is not a `Sig`, because its
            // argument type is fixed but its shape (parameter or literal) is not.
            if args.len() != 1 {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{BYTE_LEN_BUILTIN}` takes exactly one string \
                     argument, found {}",
                    args.len()
                )));
            }
            let arg = check_expr(&args[0], scope, fname, sigs)?;
            if matches!(arg.ty, IrType::Array(_)) {
                // Points at the other builtin, so the pair teaches the units (DP-L4).
                return Err(TypeError::new(format!(
                    "function '{fname}': `{BYTE_LEN_BUILTIN}` takes a string, found {} — use \
                     `{LEN_BUILTIN}(xs)` for an array. The units differ: \
                     `{BYTE_LEN_BUILTIN}` counts BYTES up to the NUL, `{LEN_BUILTIN}` counts \
                     ELEMENTS",
                    arg.ty
                )));
            }
            if arg.ty != IrType::Str {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{BYTE_LEN_BUILTIN}` takes a string, found {}",
                    arg.ty
                )));
            }
            // A BUILT string is not a pointer to bytes that exist — it is bytes this module
            // writes into the caller's buffer at `return` time (DP-K3). Counting one would
            // walk whatever the cast expression happened to evaluate to.
            //
            // This check was MISSING in the first implementation and the consequence was
            // measured, not argued: `byte_len(x as string)` compiled all the way to a `.dll`.
            // Every other string-consuming position already calls this — arguments and
            // comparisons both do — so the omission was mine, not the design's.
            reject_built_string(
                &arg,
                fname,
                &format!("as the argument to `{BYTE_LEN_BUILTIN}`"),
            )?;
            Ok(IrExpr {
                ty: IrType::I32,
                kind: IrExprKind::ByteLen(Box::new(arg)),
            })
        }
        Expr::Call { name, args } if name == FIXED_BUILTIN || name == GROUPED_BUILTIN => {
            if args.len() != 2 {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{name}` takes exactly two arguments — a \
                     f64 and an i32 count of decimal places — found {}",
                    args.len()
                )));
            }
            let x = check_expr(&args[0], scope, fname, sigs)?;
            if x.ty != IrType::F64 {
                let how = match x.ty {
                    IrType::I32 => {
                        format!("there is no implicit conversion, write `{name}(… as f64, places)`")
                    }
                    // The last two are no expression's type; `check_expr` has refused such a
                    // call.
                    IrType::F64
                    | IrType::Bool
                    | IrType::Str
                    | IrType::Array(_)
                    | IrType::Several
                    | IrType::Nothing => {
                        format!("and there is no conversion from {} to f64", x.ty)
                    }
                };
                return Err(TypeError::new(format!(
                    "function '{fname}': `{name}` formats an f64, found {} — {how}",
                    x.ty
                )));
            }
            let places = check_expr(&args[1], scope, fname, sigs)?;
            if places.ty != IrType::I32 {
                return Err(TypeError::new(format!(
                    "function '{fname}': the places count of `{name}` must be i32, \
                     found {}",
                    places.ty
                )));
            }
            // A literal count is checked where the diagnostic is good; a computed one becomes
            // ML_ST_INDEX_OUT_OF_RANGE at run time, the same split `byte_slice` uses.
            if let Some(n) = i32_literal(&places) {
                if !(0..=FIXED_MAX_PLACES).contains(&n) {
                    return Err(TypeError::new(format!(
                        "function '{fname}': `{name}` was asked for {n} decimal \
                         places, and the range is 0..={FIXED_MAX_PLACES}. An f64 carries about \
                         15 significant digits, so a tenth place would be digits the value \
                         cannot justify"
                    )));
                }
            }
            Ok(IrExpr {
                ty: IrType::Str,
                kind: IrExprKind::Fixed {
                    x: Box::new(x),
                    places: Box::new(places),
                    grouped: name == GROUPED_BUILTIN,
                },
            })
        }
        Expr::Call { name, args } if name == BYTE_SLICE_BUILTIN => {
            // Intercepted beside `byte_len` and for the same reason: the argument types are
            // fixed but the shape is not, so it is not a `Sig`.
            if args.len() != 3 {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{BYTE_SLICE_BUILTIN}` takes exactly three arguments \
                     — a string, a start offset and an END offset — found {}",
                    args.len()
                )));
            }
            let s = check_expr(&args[0], scope, fname, sigs)?;
            if s.ty != IrType::Str {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{BYTE_SLICE_BUILTIN}` takes a string, found {}",
                    s.ty
                )));
            }
            // The same rule `byte_len` needed, for the same reason (DP-B5): a built string is
            // bytes this module will write at `return`, not a pointer to bytes that exist.
            reject_built_string(
                &s,
                fname,
                &format!("as the string argument to `{BYTE_SLICE_BUILTIN}`"),
            )?;

            let mut bounds = Vec::with_capacity(2);
            for (i, which) in [(1usize, "start"), (2usize, "end")] {
                let e = check_expr(&args[i], scope, fname, sigs)?;
                if e.ty != IrType::I32 {
                    return Err(TypeError::new(format!(
                        "function '{fname}': the {which} offset of `{BYTE_SLICE_BUILTIN}` must \
                         be i32, found {} — there is no implicit conversion (write \
                         `{} as i32` if that is what you mean)",
                        e.ty, e.ty
                    )));
                }
                bounds.push(e);
            }
            let to = bounds.pop().expect("two bounds");
            let from = bounds.pop().expect("two bounds");

            // The literal half of DP-B2's mitigation. `to` is an END, not a length, so
            // `byte_slice(s, 2, 3)` is one byte — and the way that mistake shows up first is
            // a span that runs backwards. Caught here, where the diagnostic can show both
            // numbers; the rest becomes ML_ST_INDEX_OUT_OF_RANGE at run time.
            if let Some(f) = i32_literal(&from) {
                if f < 0 {
                    return Err(TypeError::new(format!(
                        "function '{fname}': `{BYTE_SLICE_BUILTIN}` was given a negative start \
                         offset ({f}) — offsets count bytes from the front of the string"
                    )));
                }
                if let Some(t) = i32_literal(&to) {
                    if t < f {
                        // The rewrite reads `t` as a length, so it needs `t` to be one and
                        // `f + t` to be an offset a source can spell.
                        let hint = match f.checked_add(t) {
                            Some(end) if t >= 0 => format!(
                                ". For {t} bytes starting at {f}, write \
                                 `{BYTE_SLICE_BUILTIN}(s, {f}, {end})`"
                            ),
                            Some(_) | None => String::new(),
                        };
                        return Err(TypeError::new(format!(
                            "function '{fname}': `{BYTE_SLICE_BUILTIN}(s, {f}, {t})` runs \
                             backwards — the third argument is the END offset, not a length, \
                             so the span is `[{f}, {t})`{hint}"
                        )));
                    }
                }
            }
            Ok(IrExpr {
                ty: IrType::Str,
                kind: IrExprKind::ByteSlice {
                    s: Box::new(s),
                    from: Box::new(from),
                    to: Box::new(to),
                },
            })
        }
        Expr::TryCall { name, .. } => Err(misplaced_try(name, scope, fname, sigs)),
        Expr::Call { name, args } => {
            let Some(sig) = sigs.get(name) else {
                if let Some((name, _, args)) = called_positions(e, sigs) {
                    check_keys(name, args, scope, fname)?;
                    return Err(TypeError::new(format!(
                        "function '{fname}': `{name}(…)` is a list of its own, and stands alone \
                         after `return`, `let xs =` or `xs =` — give it a name first, and use \
                         the name here"
                    )));
                }
                return match chooser(name) {
                    Some(op) => check_chooser(op, name, args, scope, fname, sigs),
                    None => Err(unknown_function(fname, name)),
                };
            };
            if !sig.results.is_empty() {
                return Err(not_one_value(name, scope, fname, sigs));
            }
            // Before the mark: with it or without, neither of the two is a value.
            refuse_no_value(name, fname, sigs)?;
            // A fallible callee lowers to `int32 status` + an out-param, so it is not a value
            // and cannot sit in an expression (DP-C1).
            if sig.fallible {
                return Err(TypeError::new(format!(
                    "function '{fname}': '{name}' is fallible (`-> T!`) — call it with `try`, \
                     as in `let x = try {name}(…)`, so its failure propagates. The value is \
                     received first: `try {name}(…)` cannot stand inside a larger expression"
                )));
            }
            Ok(IrExpr {
                ty: sig.ret,
                kind: IrExprKind::Call {
                    name: name.clone(),
                    args: check_args(args, name, scope, fname, sigs)?,
                },
            })
        }
        Expr::Unary { op, operand } => {
            let operand = check_expr(operand, scope, fname, sigs)?;
            let (ir_op, ty) = match op {
                ast::UnOp::Neg => {
                    if !matches!(operand.ty, IrType::F64 | IrType::I32) {
                        return Err(TypeError::new(format!(
                            "function '{fname}': unary `-` needs f64 or i32, found {}",
                            operand.ty
                        )));
                    }
                    (IrUnOp::Neg, operand.ty)
                }
                ast::UnOp::Not => {
                    if operand.ty != IrType::Bool {
                        return Err(TypeError::new(format!(
                            "function '{fname}': unary `!` needs bool, found {}",
                            operand.ty
                        )));
                    }
                    (IrUnOp::Not, IrType::Bool)
                }
            };
            Ok(IrExpr {
                ty,
                kind: IrExprKind::Unary {
                    op: ir_op,
                    operand: Box::new(operand),
                },
            })
        }
        Expr::Cast { to, operand } => {
            let operand = check_expr(operand, scope, fname, sigs)?;
            let to = ir_type(*to);
            // Numeric only, plus `i32 as string`. `bool` is neither a source nor a target:
            // numbers are not truthy and truth is not numeric, which is the stance conditions
            // already take.
            //
            // `i32 as string` is the ONLY way into `string` (DP-K5/K6). `f64 as string` is out
            // of scope because it is not needed, not because it is hard: decimal money reduces
            // to integer cents with `round(x*100.0) as i32`, and that was measured through a
            // real host. Nothing converts OUT of `string` — parsing text is a different slice,
            // and `as` must not look like it does that.
            let ok = matches!(
                (operand.ty, to),
                (IrType::I32, IrType::F64)
                    | (IrType::F64, IrType::I32)
                    | (IrType::I32, IrType::I32)
                    | (IrType::F64, IrType::F64)
                    | (IrType::I32, IrType::Str)
            );
            if !ok {
                // The hint has to fit the SOURCE type, not just the target: telling someone
                // casting a `bool` to "convert to whole units first" is advice for a problem
                // they do not have. Caught by reading the rejection-list transcript, which is
                // what that list is for.
                let hint = if to == IrType::Str && operand.ty == IrType::F64 {
                    " — only `i32 as string` exists; for a decimal, convert to whole units \
                     first (for example `round(x * 100.0) as i32`)"
                } else if to == IrType::Str {
                    " — only `i32 as string` exists"
                } else if operand.ty == IrType::Str {
                    " — a string is opaque bytes to the module; reading a number out of text \
                     is not part of this language"
                } else {
                    " — `as` converts between f64 and i32 only, and bool is not convertible"
                };
                return Err(TypeError::new(format!(
                    "function '{fname}': cannot cast {} to {to}{hint}",
                    operand.ty
                )));
            }
            Ok(IrExpr {
                ty: to,
                kind: IrExprKind::Cast {
                    to,
                    operand: Box::new(operand),
                },
            })
        }
        Expr::Binary { op, lhs, rhs } => {
            // DP-D5: `/ 0` and `% 0` written literally are rejected. The operators are total
            // at runtime, so this changes no value — it catches the one case that is
            // statically decidable and certainly a mistake. Deliberately SYNTACTIC, not
            // constant folding: `let z = 0  a / z` still compiles, because the runtime rule
            // covers it. `f64 / 0.0` also still compiles — that is `inf`, a defined value.
            // A `const` is different: it was folded into its literal before this ran
            // (`fold_constants`, SPEC-constants DP-K5), so `a / ZERO` is caught here.
            if matches!(op, BinOp::Div | BinOp::Rem) && matches!(**rhs, Expr::Int(0)) {
                return Err(TypeError::new(format!(
                    "function '{fname}': dividing by the literal 0 is rejected — `{}` by zero is \
                     defined as 0 at runtime (SPEC-i32-division DP-D1), but writing the zero out \
                     is always a mistake",
                    if matches!(op, BinOp::Div) { "/" } else { "%" }
                )));
            }
            let lhs = check_expr(lhs, scope, fname, sigs)?;
            let rhs = check_expr(rhs, scope, fname, sigs)?;
            // Comparing a BUILT string would need its bytes to exist before the caller's
            // buffer is in play (DP-K3). Concatenating two of them is fine — that is one
            // longer append, not a second place to live.
            //
            // A SPAN is the exception, and the reason is the whole of DP-C3: a concatenation
            // and an `i32 as string` name bytes the module has not produced yet, while
            // `byte_slice(s, …)` names bytes already sitting inside a borrowed `s`. So the
            // relaxation does not weaken the rule for the other two — their refusal is
            // "there are no bytes", which has not changed.
            if matches!(op, BinOp::Eq | BinOp::Ne) {
                let spans = usize::from(is_span(&lhs)) + usize::from(is_span(&rhs));
                if spans == 2 {
                    // DP-C5: two spans need two range checks and two lengths. Smallest thing
                    // first (`SPEC-string-return` §0.2), and the diagnostic says which
                    // decision this is rather than falling through to the generic message.
                    return Err(TypeError::new(format!(
                        "function '{fname}': comparing one `{BYTE_SLICE_BUILTIN}` against \
                         another is not in the language yet — compare a span against a \
                         literal or a `string` parameter \
                         (`SPEC-string-slice-compare` DP-C5)"
                    )));
                }
                if !is_span(&lhs) {
                    reject_built_string(&lhs, fname, "on the left of a comparison")?;
                }
                if !is_span(&rhs) {
                    reject_built_string(&rhs, fname, "on the right of a comparison")?;
                }
                // DP-C2 (an out-of-range span is a status, not `false`) is enforced where
                // indexing's identical rule is: a walk over the finished body, because this
                // function cannot see the signature. See `first_span_compare`.
            }
            let (irop, ty) = check_binop(*op, lhs.ty, rhs.ty, fname)?;
            Ok(IrExpr {
                ty,
                kind: IrExprKind::Binary {
                    op: irop,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
            })
        }
    }
}

fn check_binop(
    op: BinOp,
    lt: IrType,
    rt: IrType,
    fname: &str,
) -> Result<(IrBinOp, IrType), TypeError> {
    let sym = op.symbol();
    // Only for the pair that has a conversion: `bool as i32` does not exist.
    let convert = match (lt, rt) {
        (IrType::F64, IrType::I32) | (IrType::I32, IrType::F64) => {
            " — write the conversion, `… as f64` or `… as i32`"
        }
        _ => "",
    };
    let needs_two_numbers = || {
        TypeError::new(format!(
            "function '{fname}': `{sym}` expects two f64 or two i32 operands, found {lt} and \
             {rt}{convert}"
        ))
    };
    match op {
        // Both sides bool, result bool. Numbers are not truthy — the same stance the `if`
        // and `while` conditions already take.
        BinOp::And | BinOp::Or => match (lt, rt) {
            (IrType::Bool, IrType::Bool) => Ok((map_op(op), IrType::Bool)),
            _ => Err(TypeError::new(format!(
                "function '{fname}': `{sym}` expects two bool operands, found {lt} and {rt}"
            ))),
        },
        // Same numeric type on both sides; no implicit i32/f64 mixing (DP-I2).
        //
        // `+` also concatenates two strings (SPEC-string-concat DP-K2). It does NOT accept a
        // string and a number: DP-K1 keeps the no-implicit-conversion rule exactly as strict
        // for strings as it already is for `f64` and `i32`, so `n as string` is required. The
        // message says so rather than only refusing — the fix is one token away.
        BinOp::Add if lt == IrType::Str || rt == IrType::Str => match (lt, rt) {
            (IrType::Str, IrType::Str) => Ok((map_op(op), IrType::Str)),
            (IrType::Str, other) | (other, IrType::Str) => {
                // Each type gets the way that exists for it. One sentence for all of them told
                // the author of `"x" + 1.5` to write an `f64 as string` that is refused too.
                let how = match other {
                    IrType::I32 => "write `… as string`".to_string(),
                    IrType::F64 => format!("write `{FIXED_BUILTIN}(x, places)`"),
                    IrType::Array(IrArrayElem::I32) => {
                        "join one element at a time, `…[i] as string`".to_string()
                    }
                    IrType::Array(IrArrayElem::F64) => {
                        format!("join one element at a time, `{FIXED_BUILTIN}(…[i], places)`")
                    }
                    IrType::Bool
                    | IrType::Str
                    | IrType::Array(IrArrayElem::Bool)
                    | IrType::Several
                    | IrType::Nothing => format!(
                        "and there is no conversion from {other} to text; choose between \
                         literals with `if` on a bool"
                    ),
                };
                Err(TypeError::new(format!(
                    "function '{fname}': cannot concatenate string and {other} — nothing is \
                     converted implicitly, {how}"
                )))
            }
            _ => unreachable!("guarded on one side being Str"),
        },
        BinOp::Add | BinOp::Sub | BinOp::Mul => match (lt, rt) {
            (IrType::F64, IrType::F64) => Ok((map_op(op), IrType::F64)),
            (IrType::I32, IrType::I32) => Ok((map_op(op), IrType::I32)),
            _ => Err(needs_two_numbers()),
        },
        // `/` takes both numeric types. The two are lowered differently, though: `f64 /` is a
        // plain operator because `f64 /0` is `inf`, while `i32 /` is guarded in codegen — the
        // plain Rust operator panics on BOTH `b == 0` and `i32::MIN / -1`, and a panic in a
        // generated module spins in the emitted `loop {}` handler (STATUS §5-4).
        BinOp::Div => match (lt, rt) {
            (IrType::F64, IrType::F64) => Ok((map_op(op), IrType::F64)),
            (IrType::I32, IrType::I32) => Ok((map_op(op), IrType::I32)),
            _ => Err(needs_two_numbers()),
        },
        // DP-D4: `%` is i32-only. Floating-point remainder is a separate semantic argument
        // (C's `fmod` truncates toward zero, IEEE `remainder` rounds to nearest-even), and
        // this slice does not settle it.
        BinOp::Rem => match (lt, rt) {
            (IrType::I32, IrType::I32) => Ok((map_op(op), IrType::I32)),
            _ => Err(TypeError::new(format!(
                "function '{fname}': operator % expects two i32 operands, found {lt} and {rt} \
                 — f64 remainder is out of scope (SPEC-i32-division DP-D4)"
            ))),
        },
        BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => match (lt, rt) {
            (IrType::F64, IrType::F64) | (IrType::I32, IrType::I32) => {
                Ok((map_op(op), IrType::Bool))
            }
            (IrType::Str, IrType::Str) => Err(TypeError::new(format!(
                "function '{fname}': `{sym}` cannot order strings — only `==` and `!=` compare \
                 them. To ask whether a byte is one of several, compare it with each"
            ))),
            _ => Err(needs_two_numbers()),
        },
        BinOp::Eq | BinOp::Ne => {
            // An array value is a borrowed pointer, so the emitted `==` compared two
            // addresses: equal contents in two buffers were unequal.
            if matches!(lt, IrType::Array(_)) || matches!(rt, IrType::Array(_)) {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{sym}` cannot compare arrays — compare them element by \
                     element, with `len` and an index"
                )));
            }
            if lt != rt {
                return Err(TypeError::new(format!(
                    "function '{fname}': `{sym}` requires equal operand types, found {lt} and \
                     {rt}{convert}"
                )));
            }
            Ok((map_op(op), IrType::Bool))
        }
    }
}

fn map_op(op: BinOp) -> IrBinOp {
    match op {
        BinOp::Add => IrBinOp::Add,
        BinOp::Sub => IrBinOp::Sub,
        BinOp::Mul => IrBinOp::Mul,
        BinOp::Div => IrBinOp::Div,
        BinOp::Rem => IrBinOp::Rem,
        BinOp::Lt => IrBinOp::Lt,
        BinOp::Gt => IrBinOp::Gt,
        BinOp::Le => IrBinOp::Le,
        BinOp::Ge => IrBinOp::Ge,
        BinOp::Eq => IrBinOp::Eq,
        BinOp::Ne => IrBinOp::Ne,
        BinOp::And => IrBinOp::And,
        BinOp::Or => IrBinOp::Or,
    }
}
