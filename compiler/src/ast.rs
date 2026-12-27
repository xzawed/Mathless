//! Mathless AST — Phase 1 MVP subset (D15): `export fn`, `f64`/`bool`, `if`, `return`,
//! arithmetic and comparison expressions.

#[derive(Debug, PartialEq, Clone)]
pub struct Module {
    pub functions: Vec<Function>,
    /// Module-scoped error-code declarations (`error NAME = N`), for fallible functions (D17).
    pub errors: Vec<ErrorDecl>,
    /// Module-scoped constants (`const` / `export const`), SPEC-constants.
    pub consts: Vec<ConstDecl>,
}

/// `error NAME = N` — a module-defined domain error code (Q13: positive i32).
#[derive(Debug, PartialEq, Clone)]
pub struct ErrorDecl {
    pub name: String,
    pub code: i32,
}

/// `const NAME = <literal>` or `export const NAME = <literal>` (SPEC-constants).
///
/// A named literal (DP-K5): the typechecker folds every use into the literal before it checks
/// anything, so a constant meets every check its literal would. Only `export const` crosses
/// the boundary — into the bindings and the fingerprint (DP-K1).
#[derive(Debug, PartialEq, Clone)]
pub struct ConstDecl {
    pub name: String,
    pub value: ConstValue,
    pub exported: bool,
}

/// A constant's value as written, sign already applied. Range and type are the
/// typechecker's to judge (DP-K2), so an out-of-range integer still parses.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ConstValue {
    Int(i64),
    Float(f64),
    Bool(bool),
}

#[derive(Debug, PartialEq, Clone)]
pub struct Function {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Type,
    /// `-> (goods: i32, ship: i32)` — two or more when `ret` is [`Type::Several`], empty
    /// otherwise (SPEC-several-results). The names are documentation the compiler checks; they
    /// bind nothing in the body.
    pub results: Vec<NamedResult>,
    /// `-> T!` — the function may `fail`; it lowers to the D17 ABI (i32 status + out-param).
    pub fallible: bool,
    /// `export fn` — reachable by hosts. A bare `fn` is internal: it is emitted as a plain
    /// Rust function, so it never appears in the export table or the generated bindings.
    pub exported: bool,
    pub body: Vec<Stmt>,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    /// `out p: T` — caller-allocates out-parameter: write-only and export-only
    /// (SPEC-out-params DP-O4/O5).
    pub out: bool,
}

/// One of the results of an internal function that has several.
#[derive(Debug, PartialEq, Clone)]
pub struct NamedResult {
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Type {
    /// `string` — a NUL-terminated byte sequence that the module never owns.
    ///
    /// Legal in a **parameter** (borrowed from the host, D16) and as a **return**. An export
    /// writes the bytes into the host's own buffer under the Q12 protocol, so its `!` is not
    /// optional (SPEC-string-return); an internal function's text is a piece of the text that
    /// calls it (SPEC-text-functions).
    ///
    /// NOT a local and not an `out`: both would ask where the bytes live and who frees them, and
    /// no slice has decided that.
    Str,
    F64,
    Bool,
    I32,
    /// `[T]` — an array: a parameter, **borrowed** and read-only for the duration of the call
    /// (D16 rule 1); or a list, which belongs to the block that made it (SPEC-module-lists).
    /// Scalar elements only.
    ///
    /// The element type is [`ArrayElem`] rather than a boxed `Type`, so "scalar elements
    /// only" is a fact the type system holds rather than a check someone has to remember —
    /// and so this enum stays `Copy`.
    Array(ArrayElem),
    /// Several results — only ever [`Function::ret`], and [`Function::results`] has the types. A
    /// variant rather than "`results` is not empty", so that code asking what a function returns
    /// cannot read a scalar where there is none.
    Several,
    /// No result: `fn check(x: i32)! { … }` (SPEC-check-functions). Only ever the
    /// [`Function::ret`] of an internal function that has the `!` — the parser refuses the rest,
    /// so nothing after it has to ask.
    Nothing,
}

/// What an array's elements may be. Deliberately smaller than [`Type`]: no strings (variable
/// length inside variable length), no nested arrays.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ArrayElem {
    F64,
    Bool,
    I32,
}

impl ArrayElem {
    /// The scalar [`Type`] one element has.
    pub fn as_type(self) -> Type {
        match self {
            ArrayElem::F64 => Type::F64,
            ArrayElem::Bool => Type::Bool,
            ArrayElem::I32 => Type::I32,
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum Stmt {
    /// `if <cond> { <body> } else { <other> }` (SPEC-else-min-max §2.1). Without an `else`,
    /// `other` is empty; `else if` is another `If`, alone in it.
    If {
        cond: Expr,
        body: Vec<Stmt>,
        other: Vec<Stmt>,
    },
    /// `while <cond> { <body> }`. Not a terminator — the body may run zero times.
    While { cond: Expr, body: Vec<Stmt> },
    /// `for <var> in <from>..<to> { <body> }` — `to` is not visited (SPEC-for-range). Not a
    /// terminator either.
    For {
        var: String,
        from: Expr,
        to: Expr,
        body: Vec<Stmt>,
    },
    /// `break` — end the innermost loop around it (SPEC-break). The parser has made sure that
    /// there is one and that nothing follows in the same block.
    Break,
    /// `return <expr>`.
    Return(Expr),
    /// `return` alone — leaves a function that has no result, with success.
    ReturnNothing,
    /// `fail <CODE>` — fail with a declared error code (only in a fallible function).
    Fail(String),
    /// `let <NAME> = <EXPR>` / `let mut <NAME> = <EXPR>` — a block-scoped local binding.
    /// `mutable` marks it reassignable by [`Stmt::Assign`].
    Let {
        name: String,
        value: Expr,
        mutable: bool,
    },
    /// `<NAME>[<INDEX>] = <VALUE>` — write one element of a list (SPEC-module-lists §2.2).
    SetElem {
        name: String,
        index: Expr,
        value: Expr,
    },
    /// `<NAME> = <EXPR>` — reassign a mutable local. A statement, never an expression
    /// (DP-M3), so `a = b = c` does not parse and assignment produces no value.
    Assign { name: String, value: Expr },
    /// `result <expr>` — declare the length of an array return (SPEC-array-return §2.4).
    ///
    /// **This is where the capacity check happens, and that is the whole reason the statement
    /// exists.** Q12 promises that a truncated call writes nothing, and string return kept
    /// that promise with a two-pass count-then-copy. Array elements have to be COMPUTED, so
    /// they cannot be walked twice — writing as you go would leave partial writes behind on
    /// truncation and break the protocol. Declaring the length first moves the check ahead of
    /// the first write, which is the only shape that keeps Q12 intact (§2.4's rejected table).
    ///
    /// It must DOMINATE every [`Stmt::ResultSet`], not merely precede one in source order:
    /// `if b { result n }` satisfies "exactly one, first" and still skips the check when `b`
    /// is false. Typeck enforces that by allowing it only in the function's top-level block.
    ResultLen(Expr),
    /// `result[<index>] = <value>` — write one element of an array return.
    ///
    /// Write-only, like an `out` parameter and for the same reason: it is the host's buffer.
    /// The index is bounds-checked against the declared length, and a violation is
    /// `ML_ST_INDEX_OUT_OF_RANGE` — the same reserved negative array INPUT uses, not a new one.
    ResultSet { index: Expr, value: Expr },
    /// `<dest> = try <callee>(<args>)` — call a fallible function, propagating its status.
    ///
    /// A STATEMENT and not an expression (DP-F2): a number or a bool that can fail is received
    /// before it is used. The one place `try` stands inside an expression is in front of a call
    /// that is a piece of a returned text, [`Expr::TryCall`]; the typechecker refuses the rest.
    TryCall {
        dest: TryDest,
        callee: String,
        args: Vec<Expr>,
    },
    /// `<callee>(<args>)` alone. Legal for one callee, the built-in `push(xs, v)`
    /// (SPEC-growing-lists §2.1). Any other is parsed so that the typechecker, which knows the
    /// callee, can say which form the line needs.
    Call { callee: String, args: Vec<Expr> },
    /// `let (<NAME>, _, …) = [try] <callee>(<args>)` — receive every result of one call
    /// (SPEC-several-results §2.2). `None` is `_`. Always immutable, always new names.
    ///
    /// A statement for the same reason [`Stmt::TryCall`] is one: several results are not a
    /// value, so no expression can hold them.
    LetMany {
        names: Vec<Option<String>>,
        tried: bool,
        callee: String,
        args: Vec<Expr>,
    },
    /// `return (<EXPR>, <EXPR>, …)` — two or more, one for each declared result.
    ReturnMany(Vec<Expr>),
}

/// Where a [`Stmt::TryCall`] puts the value it received. The three statement positions `try` is
/// allowed in (DP-F2), and a statement of its own, which receives nothing.
#[derive(Debug, PartialEq, Clone)]
pub enum TryDest {
    Let {
        name: String,
        mutable: bool,
    },
    Assign(String),
    Return,
    /// `try check(x)` — only a function without a result (SPEC-check-functions DP-AB1).
    Nothing,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum UnOp {
    /// `-e` — arithmetic negation (numeric operands only).
    Neg,
    /// `!e` — logical not (`bool` only; Rust's `!` is bitwise on integers, so the type rule
    /// is what keeps the lowering honest).
    Not,
}

#[derive(Debug, PartialEq, Clone)]
pub enum Expr {
    Number(f64),
    /// `"…"` — an ASCII string literal. Lowers to a static NUL-terminated byte array.
    Str(String),
    Int(i64),
    Bool(bool),
    Var(String),
    /// `NAME(arg, …)` — a call to another function in this module.
    Call {
        name: String,
        args: Vec<Expr>,
    },
    /// `try NAME(arg, …)` inside a larger expression. Legal only as a piece of a returned text
    /// (SPEC-text-functions DP-AA2). Alone after `return`, `let x =` or `x =` it is
    /// [`Stmt::TryCall`] and never this node: the parser turns one into the other.
    TryCall {
        name: String,
        args: Vec<Expr>,
    },
    Unary {
        op: UnOp,
        operand: Box<Expr>,
    },
    /// `e as T` — an explicit numeric conversion. There is no implicit widening: DP-I2's
    /// "no silent mixing" stands, this only gives a way to say it (SPEC-numeric-conversion).
    Cast {
        to: Type,
        operand: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// `if <cond> { <then> } else { <other> }` where a value stands (SPEC-else-min-max §2.2).
    /// `else if` is another `If` in `other`.
    If {
        cond: Box<Expr>,
        then: Box<Expr>,
        other: Box<Expr>,
    },
    /// `NAME[index]` — read one element of an array.
    ///
    /// The base is a NAME, not an expression: an array is a parameter or a list, and both have
    /// one, so saying so here makes `f(x)[0]` a parse error with a message about arrays instead
    /// of a type error about something else.
    Index {
        name: String,
        index: Box<Expr>,
    },
    /// `[value; length]` — a new list. Legal only as everything to the right of `let xs =` or
    /// `xs =` (SPEC-module-lists §2.1); parsed anywhere, so that the typechecker can say so.
    NewList {
        value: Box<Expr>,
        length: Box<Expr>,
    },
    /// `NAME[from..to]` — a new list with those elements of an array. Legal only where the name
    /// of an array is a copy: all of what a `return` gives, or of what stands to the right of
    /// `let xs =` or `xs =` (SPEC-growing-lists §2.2). Parsed anywhere, like [`Expr::NewList`].
    Part {
        name: String,
        from: Box<Expr>,
        to: Box<Expr>,
    },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    /// `%` — remainder. i32 only, and total: `x % 0 == 0` (SPEC-i32-division DP-D1/D4).
    Rem,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
    /// `&&` — short-circuiting conjunction (SPEC-logical-ops DP-B2).
    And,
    /// `||` — short-circuiting disjunction.
    Or,
}

impl BinOp {
    /// How the author wrote it. A diagnostic that prints the variant says `Ge` to someone who
    /// typed `>=`.
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Lt => "<",
            BinOp::Gt => ">",
            BinOp::Le => "<=",
            BinOp::Ge => ">=",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}
