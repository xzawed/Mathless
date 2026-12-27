//! Typed, backend-independent IR (W3).
//!
//! Per **D19 / Q11** this IR is deliberately **not** Rust and not Object-Pascal source —
//! it is an independent typed tree so a future C-emit backend stays possible. The W4
//! codegen lowers *this* to `no_std` + `extern "C"` + `repr(C)` Rust.
//!
//! Every [`IrExpr`] carries its resolved [`IrType`], so the backend never re-infers types.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IrType {
    /// Lowered as `*const u8`: borrowed for the call (D16 rule 1), never owned.
    Str,
    F64,
    Bool,
    I32,
    /// `[T]`. A parameter is borrowed for the call and lowered as `*const T` **plus** an `i32`
    /// length the compiler appends (SPEC-array-input DP-A2). A local of this type is a list,
    /// made by [`IrStmt::NewList`].
    Array(IrArrayElem),
    /// Several results (SPEC-several-results). Only an internal function's [`IrFunction::ret`]
    /// is this — no expression, parameter or export — and [`IrFunction::results`] has the types.
    Several,
    /// No result (SPEC-check-functions). Only the [`IrFunction::ret`] of an internal fallible
    /// function: what comes back from it is its status.
    Nothing,
}

/// What an array's elements may be — scalars, and that is a fact of the type rather than a
/// check: no strings (variable length inside variable length), no nesting.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IrArrayElem {
    F64,
    Bool,
    I32,
}

impl IrArrayElem {
    /// The type one element has once it is read out.
    pub fn scalar(self) -> IrType {
        match self {
            IrArrayElem::F64 => IrType::F64,
            IrArrayElem::Bool => IrType::Bool,
            IrArrayElem::I32 => IrType::I32,
        }
    }
}

impl std::fmt::Display for IrType {
    /// The **surface** spelling. Diagnostics quote what the user wrote (`f64`), not the
    /// Rust variant name (`F64`).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            IrType::Str => "string",
            IrType::F64 => "f64",
            IrType::Bool => "bool",
            IrType::I32 => "i32",
            // The manifest quotes this, so an array parameter changes the fingerprint and a
            // changed element type changes it again (SPEC-array-input 2.7). Measured by
            // `iface_hash.rs`'s mutation table — this sentence stood unmeasured from the
            // array slice until 2026-09-15, which is what that table was written to end.
            IrType::Array(IrArrayElem::F64) => "[f64]",
            IrType::Array(IrArrayElem::Bool) => "[bool]",
            IrType::Array(IrArrayElem::I32) => "[i32]",
            // A diagnostic about such a function writes its results out (`typeck::spelled`).
            IrType::Several => "several results",
            IrType::Nothing => "nothing",
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct IrModule {
    pub functions: Vec<IrFunction>,
    /// Module-defined error codes (D17), used by the header/unit generators and resolved
    /// into [`IrStmt::Fail`] by the typechecker.
    pub errors: Vec<IrErrorDecl>,
    /// `export const` declarations, in declaration order (SPEC-constants). Only these: a plain
    /// `const` is folded away before IR exists and must never reach a binding or the
    /// fingerprint (DP-K1), so it has no place here to leak from.
    pub consts: Vec<IrConstDecl>,
}

#[derive(Debug, PartialEq)]
pub struct IrErrorDecl {
    pub name: String,
    pub code: i32,
}

/// An `export const` — an i32 the host compiles in by name (SPEC-constants DP-K2).
#[derive(Debug, PartialEq)]
pub struct IrConstDecl {
    pub name: String,
    pub value: i32,
}

#[derive(Debug, PartialEq)]
pub struct IrFunction {
    pub name: String,
    pub params: Vec<IrParam>,
    pub ret: IrType,
    /// The types of several results, in order; empty unless `ret` is [`IrType::Several`]. Their
    /// names end in typecheck: nothing after it reads them.
    pub results: Vec<IrType>,
    /// Fallible (`-> T!`): lowers to `int32 status` return + a `*mut T` out-param (D17).
    ///
    /// Also `true` for an internal `-> string` without the `!`: it runs only for the sake of a
    /// text that is fallible, so an i32 overflow in it is `-3` (SPEC-text-functions §2.3).
    pub fallible: bool,
    /// Exported to hosts. Internal functions are emitted as plain Rust functions, so they
    /// stay out of the export table and out of the generated bindings.
    pub exported: bool,
    pub body: Vec<IrStmt>,
}

#[derive(Debug, PartialEq)]
pub struct IrParam {
    pub name: String,
    pub ty: IrType,
    /// Lowered as `*mut T` and written through, exactly like D17's implicit `out_value`.
    /// Declared outs keep source order; `out_value` is appended after all of them (DP-O1).
    pub out: bool,
}

#[derive(Debug, PartialEq)]
pub enum IrStmt {
    /// `if <cond> { <body> } else { <other> }`. `other` is empty when there is no `else` or
    /// nothing in it, and holds one more `If` for `else if` (SPEC-else-min-max §2.1).
    If {
        cond: IrExpr,
        body: Vec<IrStmt>,
        other: Vec<IrStmt>,
    },
    /// `while <cond> { <body> }`. Deliberately **not** a terminator (see
    /// [`block_always_leaves`]): the body may run zero times.
    While { cond: IrExpr, body: Vec<IrStmt> },
    /// `for <var> in <from>..<to> { <body> }` (SPEC-for-range §2). Both bounds are i32 and are
    /// evaluated once, `from` first, before the first pass; `to` is not visited; `var` is a new
    /// immutable i32 of the body. A backend owes one thing beyond that: **the step cannot
    /// overflow**, so counting to `i32::MAX` ends, and reports nothing. Not a terminator.
    For {
        var: String,
        from: IrExpr,
        to: IrExpr,
        body: Vec<IrStmt>,
    },
    /// `break` — end the innermost `While` or `For` around it. Nothing more of that loop is
    /// computed, its condition included. Always the last statement of its block.
    Break,
    /// In a function that returns an array this is the name of one: a list, which goes to the
    /// caller, or a parameter, of which the caller gets a copy.
    Return(IrExpr),
    /// `result <len>` — declare the length of an array return (SPEC-array-return §2.4).
    ///
    /// Lowers to the capacity check: write `*ml_needed`, and return the truncation status if
    /// the declared length exceeds `ml_cap`. It has to come before any element write, which is
    /// why typeck only accepts it in the function's top-level block.
    ResultLen(IrExpr),
    /// `result[<index>] = <value>` — write one element of an array return.
    ResultSet { index: IrExpr, value: IrExpr },
    /// `fail` with the resolved positive error code (only in a fallible function).
    Fail(i32),
    /// `let <name> = <value>` — a local binding; `mutable` lowers to Rust `let mut`.
    Let {
        name: String,
        value: IrExpr,
        mutable: bool,
    },
    /// `<name> = <value>` — reassign a mutable local (already checked in scope, mutable,
    /// and type-compatible by the typechecker).
    Assign { name: String, value: IrExpr },
    /// `let [mut] <name> = …` or `<name> = …`, where the name is of a list (SPEC-module-lists),
    /// or `return` of one that never had a name (SPEC-growing-lists §2.2).
    ///
    /// Always a NEW list: whatever is written into it afterwards shows nowhere else. A backend
    /// owes four things. The parts of [`IrListFrom`] are evaluated once, in order. A length below
    /// zero is an empty list. No memory is [`crate::abi::ML_ST_OUT_OF_MEMORY`], and not a crash.
    /// And the memory goes back when the block that declared the name ends — by any way out,
    /// a failure included — or when the name is given another list, once that one is made. One
    /// that is returned is the caller's.
    NewList {
        to: IrListTo,
        elem: IrArrayElem,
        from: IrListFrom,
    },
    /// `<name>[<index>] = <value>` — write one element of a mutable list. The index is computed
    /// and judged first, then the value, as for [`IrStmt::ResultSet`].
    SetElem {
        name: String,
        index: IrExpr,
        value: IrExpr,
    },
    /// `push(<name>, <value>)` — a mutable list becomes one element longer (SPEC-growing-lists
    /// §2.1).
    ///
    /// The value is computed first, from the list as it was. A backend owes the elements that
    /// were there, and [`crate::abi::ML_ST_OUT_OF_MEMORY`] where there is no memory or the length
    /// is the largest i32 already. This is the one statement that changes the length of a name
    /// without giving the name another list: a length read before it is not the length after it.
    Push { name: String, value: IrExpr },
    /// `<name> = <value>` where `<name>` is an `out` parameter — the same surface statement,
    /// but it lowers to a write THROUGH a pointer. Kept as a separate variant so codegen
    /// cannot confuse the two: emitting a plain `name = …` for an out-param would assign the
    /// pointer itself and silently drop the value.
    AssignOut { name: String, value: IrExpr },
    /// `<dest> = try <callee>(<args>)` — call a fallible internal function and propagate its
    /// status on failure (SPEC-fallible-calls). A statement, never an expression.
    TryCall {
        dest: IrTryDest,
        callee: String,
        args: Vec<IrExpr>,
        /// The callee's success type — what the destination receives.
        ty: IrType,
    },
    /// `return (<e>, <e>, …)` — evaluated left to right; the first one that fails leaves the
    /// function, and those after it are not computed (SPEC-several-results §2.4).
    ///
    /// With a list among them every one is the name of a local, and no list stands twice: the
    /// typechecker has put what had to be computed or copied into statements of its own before
    /// this one (SPEC-lists-among-results §2.2). The lists are the caller's from here on.
    ReturnMany(Vec<IrExpr>),
    /// `return` alone, in a function whose [`IrFunction::ret`] is [`IrType::Nothing`].
    ReturnNothing,
    /// `let (…) = [try] <callee>(<args>)`, or `return [try] <callee>(<args>)` handing every
    /// result on. Unlike [`IrStmt::TryCall`] this also calls INFALLIBLE functions, because
    /// several results are not a value an expression could carry.
    CallMany {
        dest: IrManyDest,
        /// With `try`: the callee is fallible and its status propagates.
        tried: bool,
        callee: String,
        args: Vec<IrExpr>,
        /// The callee's `out` parameters, when it is an export that has them: position in its
        /// parameter list, and type. The backend passes a place for each; the results are then
        /// the return value followed by these. Empty for a function declared `-> (…)`.
        outs: Vec<(usize, IrType)>,
    },
}

/// Where an [`IrStmt::NewList`] puts the list. Assigning gives a name another one.
#[derive(Debug, PartialEq)]
pub enum IrListTo {
    Let { name: String, mutable: bool },
    Assign(String),
    Return,
}

/// What an [`IrStmt::NewList`] holds at first.
#[derive(Debug, PartialEq)]
pub enum IrListFrom {
    /// `[value; length]`
    Fill { value: IrExpr, length: IrExpr },
    /// The elements of the array with this name, a parameter or a list.
    Copy(String),
    /// `<array>[<from>..<to>]`: those from `from` up to, but not including, `to`. Both ends are
    /// computed, and then `0 <= from <= to <= len` is judged, before any memory is asked for: a
    /// part that is out of range is [`crate::abi::ML_ST_INDEX_OUT_OF_RANGE`] however large.
    Part {
        array: String,
        from: IrExpr,
        to: IrExpr,
    },
    /// The positions `0..len` of the arrays in `keys`, in the order of their elements
    /// (SPEC-sorted-positions). There is at least one key.
    ///
    /// The first key decides; where it is equal, the next; and where all are, the lower position
    /// comes first. A number comes before what is no number whichever way the order runs, two that
    /// are no number are equal, and so are the two zeros. Arrays of different lengths are
    /// [`crate::abi::ML_ST_INDEX_OUT_OF_RANGE`], judged before any memory is asked for.
    Positions {
        keys: Vec<(String, IrArrayElem)>,
        descending: bool,
    },
}

impl IrListFrom {
    /// The expressions it evaluates, in order. Whoever walks a body asks here.
    pub fn exprs(&self) -> impl Iterator<Item = &IrExpr> {
        match self {
            IrListFrom::Fill { value, length } => vec![value, length],
            IrListFrom::Part { from, to, .. } => vec![from, to],
            IrListFrom::Copy(_) | IrListFrom::Positions { .. } => vec![],
        }
        .into_iter()
    }
}

/// Where an [`IrStmt::CallMany`] puts the results.
#[derive(Debug, PartialEq)]
pub enum IrManyDest {
    /// One immutable local for each result, with its type; `None` drops the result, and the memory
    /// of one that is a list goes back at once.
    Let(Vec<Option<(String, IrType)>>),
    Return,
}

impl IrStmt {
    /// Does this statement leave its block for good, so that anything after it there is dead?
    /// `break` does, and it does not end the function. One answer still serves both questions,
    /// because `break` stands only in a loop and a loop answers `false`, whatever its body does.
    ///
    /// This is the single answer: [`block_always_leaves`] asks it of a block's last statement,
    /// and the typechecker's dead-code scan asks it of every earlier one.
    ///
    /// **Written as an exhaustive `match`, not a `matches!` list, on purpose.** A positive
    /// `matches!` list is invisible to the crate's `wildcard_enum_match_arm` deny, so a new
    /// variant falls into `false` without the compiler saying a word — that is exactly how
    /// #161 shipped: `return try` terminated a block by one reckoning and not by the other,
    /// because the two views were two lists. Adding a variant below is now a compile error
    /// here, and one answer serves both callers so the lists cannot drift apart again.
    pub fn is_terminator(&self) -> bool {
        match self {
            IrStmt::Return(_) | IrStmt::ReturnMany(_) | IrStmt::ReturnNothing | IrStmt::Fail(_) => {
                true
            }
            IrStmt::NewList { to, .. } => match to {
                IrListTo::Return => true,
                IrListTo::Let { .. } | IrListTo::Assign(_) => false,
            },
            IrStmt::CallMany { dest, .. } => match dest {
                IrManyDest::Return => true,
                IrManyDest::Let(_) => false,
            },
            IrStmt::Break => true,
            // `return try f(x)` leaves the function on BOTH arms — the value on success, the
            // propagated status on failure — so it terminates a block exactly as a plain
            // `return` does. The other destinations bind or assign and fall through.
            IrStmt::TryCall { dest, .. } => match dest {
                IrTryDest::Return => true,
                IrTryDest::Let { .. }
                | IrTryDest::Assign(_)
                | IrTryDest::AssignOut(_)
                | IrTryDest::Nothing => false,
            },
            // Neither `result n` nor `result[i] = v` ends a block: the first declares the
            // length and falls through to the writes, and the second is an assignment. The
            // function's exit is generated after the body, the way `-> string!` already works.
            IrStmt::ResultLen(_) | IrStmt::ResultSet { .. } => false,
            // One of the two blocks runs, and an `if` without an `else` has an empty second one.
            IrStmt::If { body, other, .. } => {
                block_always_leaves(body) && block_always_leaves(other)
            }
            // `while` may run zero times, so it does not end a block however its body ends
            // (SPEC-while DP-W2).
            IrStmt::While { .. }
            | IrStmt::For { .. }
            | IrStmt::Let { .. }
            | IrStmt::Assign { .. }
            | IrStmt::SetElem { .. }
            | IrStmt::AssignOut { .. }
            | IrStmt::Push { .. } => false,
        }
    }
}

/// Where a [`IrStmt::TryCall`] puts the value it received.
#[derive(Debug, PartialEq)]
pub enum IrTryDest {
    Let {
        name: String,
        mutable: bool,
    },
    /// A mutable local.
    Assign(String),
    /// An `out` parameter — a write THROUGH a pointer, like [`IrStmt::AssignOut`].
    AssignOut(String),
    Return,
    /// The callee has no result; only its failure goes anywhere.
    Nothing,
}

/// A type-annotated expression.
#[derive(Debug, PartialEq)]
pub struct IrExpr {
    pub ty: IrType,
    pub kind: IrExprKind,
}

#[derive(Debug, PartialEq)]
pub enum IrExprKind {
    ConstF64(f64),
    /// A string literal, stored WITHOUT its NUL; codegen appends one.
    ConstStr(String),
    ConstI32(i32),
    ConstBool(bool),
    /// Reference to a parameter/local by name.
    Var(String),
    /// A call to another function in this module. The typechecker has already resolved the
    /// callee, checked arity and argument types, and proved the call graph acyclic.
    Call {
        name: String,
        args: Vec<IrExpr>,
    },
    /// A call to a function that returns text, as a piece of the text being returned
    /// (SPEC-text-functions §2.2). Always the whole expression of a [`IrStmt::Return`] or a
    /// direct piece of its [`Concat`](IrExprKind::Concat).
    ///
    /// A BUILT string and not a value: the callee appends its bytes to the caller's buffer. It
    /// is run once to count and once to write, and the counting run meets every failure first,
    /// so a status that leaves the function always leaves before a byte is written. The `try`
    /// of the surface is not recorded: whether the callee can fail is the callee's to say.
    TextCall {
        name: String,
        args: Vec<IrExpr>,
    },
    Unary {
        op: IrUnOp,
        operand: Box<IrExpr>,
    },
    /// `e as T`. The value semantics are a **Mathless rule**, not "whatever the target's
    /// cast does": `f64 -> i32` truncates toward zero, saturates at the bounds, and maps NaN
    /// to 0 (SPEC-numeric-conversion section 2.3). Rust's `as` happens to match, but C's cast
    /// is UB out of range — a C backend has to implement this deliberately.
    Cast {
        to: IrType,
        operand: Box<IrExpr>,
    },
    Binary {
        op: IrBinOp,
        lhs: Box<IrExpr>,
        rhs: Box<IrExpr>,
    },
    /// `if <cond> { <then> } else { <other> }` as a value (SPEC-else-min-max §2.2). Both branches
    /// have this node's type; only the chosen one is evaluated. An `i32`, `f64`, `bool`, or a
    /// string that is BORROWED whichever branch gives it, so `is_built_string` is `false`.
    If {
        cond: Box<IrExpr>,
        then: Box<IrExpr>,
        other: Box<IrExpr>,
    },
    /// A string built by appending pieces into the caller's buffer
    /// (SPEC-string-concat §2.3). **Always flat and always in source order** — the
    /// typechecker collapses `a + b + c` into one node with three pieces, never a tree.
    ///
    /// Flatness is not cosmetic. The length has to be counted before a single byte is
    /// written (Q12: a truncated call leaves the buffer untouched), and with a flat list
    /// that count is a sum over the pieces. Every piece has type `Str`; a piece that is a
    /// `Cast { to: Str }` is decimal digits the module produces, and any other piece is
    /// bytes it borrows — from the source or from the host.
    ///
    /// A lone string is NOT wrapped in this: `return a` keeps the #92 path exactly.
    Concat(Vec<IrExpr>),
    /// `xs[i]` — read one element, bounds-checked against the companion length.
    ///
    /// The check is part of the LOWERING, not of this node: codegen emits it because the
    /// failure is an early return, and the typechecker has already proved the enclosing
    /// function is fallible so that early return has somewhere to go (SPEC-array-input 2.4).
    Index {
        array: String,
        index: Box<IrExpr>,
    },
    /// `len(xs)` — the companion length, read straight out of the parameter. Cannot fail, so
    /// it does not make its function fallible (SPEC-array-input 2.4).
    Len {
        array: String,
    },
    /// `fixed(x, places)` — `x` as fixed-point decimal text with exactly `places` digits after
    /// the point (`SPEC-fixed-decimals`).
    ///
    /// A BUILT string, like a concatenation: the digits exist only while they are written into
    /// the caller's buffer, so `is_built_string` must answer `true` for it.
    ///
    /// It exists because the documented in-module workaround is silently wrong three ways —
    /// `"1234.5"` for 1234.05, `"0.-7"` for -0.07, and `"21474836.47"` for fifty million
    /// (§9-53). None of the primitives it was built from is wrong; the assembly is.
    ///
    /// `grouped(x, places)` is the same node with `grouped` set: the same text with a `,`
    /// before every third integer digit (`SPEC-grouped-numbers`). One node, because
    /// everything else about the two is specified to be equal.
    Fixed {
        x: Box<IrExpr>,
        places: Box<IrExpr>,
        grouped: bool,
    },
    /// `byte_slice(s, from, to)` — the half-open span `[from, to)` of a BORROWED string.
    ///
    /// `to` is an end offset, not a length (DP-B2), so `byte_slice(s, 2, byte_len(s))` is
    /// "from byte 2 to the end" and the two builtins measure the same space.
    ///
    /// This is a BUILT string: the bytes it names are copied into the caller's buffer at
    /// `return` time, exactly like a concatenation, so `is_built_string` must answer `true`
    /// for it. And it is LENGTH-bounded, not NUL-bounded — every writer emitted before this
    /// slice stopped at the source NUL, and reusing one of those would silently return the
    /// suffix (`SPEC-string-slice` §2.5).
    ByteSlice {
        s: Box<IrExpr>,
        from: Box<IrExpr>,
        to: Box<IrExpr>,
    },
    /// `byte_len(s)` — bytes up to the first NUL, the terminator NOT counted
    /// (SPEC-string-length DP-L1).
    ///
    /// A different node from [`Len`] because it is a different computation, not just a
    /// different type: an array's length is HANDED to the module alongside the pointer and
    /// costs nothing, while this one WALKS to the NUL. It cannot fail either — there is no
    /// condition to report — but the reason is not the array's (SPEC §2.3).
    ByteLen(Box<IrExpr>),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IrUnOp {
    /// Arithmetic negation. Overflow wraps, same rule as the rest of i32 arithmetic
    /// (DP-I4), so `-i32::MIN == i32::MIN`.
    Neg,
    /// Logical not. `bool` only — the typechecker guarantees it, because Rust's `!` would
    /// silently become a bitwise complement on an integer.
    Not,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    Div,
    /// `%` — remainder. i32 only; lowered with the same zero guard as `Div`.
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
    /// `min(a, b)` — both operands computed, the first of two equals, NaN if either is NaN
    /// (SPEC-else-min-max §2.3). An operator and not a call, so that it is a node of the exact
    /// tree exactly as `+` is (§2.4).
    Min,
    /// `max(a, b)`, likewise.
    Max,
}

/// The first array an index reads, anywhere in `body`. `None` if nothing is indexed.
///
/// Exhaustive on both enums on purpose: a new statement or expression that can hold an index
/// must say so here, or DP-A3 would stop covering it and an infallible function would lower
/// an early return that has nowhere to go.
pub fn first_index(body: &[IrStmt]) -> Option<String> {
    body.iter().find_map(|s| match s {
        IrStmt::If { cond, body, other } => first_index_in(cond)
            .or_else(|| first_index(body))
            .or_else(|| first_index(other)),
        IrStmt::While { cond, body } => first_index_in(cond).or_else(|| first_index(body)),
        IrStmt::For { from, to, body, .. } => first_index_in(from)
            .or_else(|| first_index_in(to))
            .or_else(|| first_index(body)),
        // The INDEX is searched first and on purpose: `result[xs[i]] = v` indexes an input
        // array inside the subscript, and that is the one this scan is looking for.
        IrStmt::ResultSet { index, value } => {
            first_index_in(index).or_else(|| first_index_in(value))
        }
        // The write can be out of range like a read, whatever its index is.
        IrStmt::SetElem { name, .. } => Some(name.clone()),
        // A part can be out of range like an element, whatever its ends are.
        IrStmt::NewList { from, .. } => match from {
            IrListFrom::Part { array, .. } => Some(array.clone()),
            IrListFrom::Fill { .. } | IrListFrom::Copy(_) => from.exprs().find_map(first_index_in),
            // Several of different lengths fail too, but nothing here is indexed. A body that is
            // refused for the memory hears about that.
            IrListFrom::Positions { .. } => None,
        },
        IrStmt::ResultLen(e)
        | IrStmt::Return(e)
        | IrStmt::Let { value: e, .. }
        | IrStmt::Assign { value: e, .. }
        | IrStmt::AssignOut { value: e, .. }
        | IrStmt::Push { value: e, .. } => first_index_in(e),
        IrStmt::TryCall { args, .. } | IrStmt::CallMany { args, .. } | IrStmt::ReturnMany(args) => {
            args.iter().find_map(first_index_in)
        }
        IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => None,
    })
}

/// The expression half of [`first_index`]: the first array `e` reads, at any depth.
pub fn first_index_in(e: &IrExpr) -> Option<String> {
    match &e.kind {
        IrExprKind::Index { array, index } => {
            Some(first_index_in(index).unwrap_or_else(|| array.clone()))
        }
        IrExprKind::Unary { operand, .. }
        | IrExprKind::Cast { operand, .. }
        | IrExprKind::ByteLen(operand) => first_index_in(operand),
        // A span's offsets are ordinary expressions and an index can hide in either, so
        // all three children answer. (`byte_slice` itself needs `-> T!` for its own
        // out-of-range status, but that is DP-B4's business, not this walker's.)
        IrExprKind::ByteSlice { s, from, to } => first_index_in(s)
            .or_else(|| first_index_in(from))
            .or_else(|| first_index_in(to)),
        // Same shape, same reason: `fixed(xs[i] as f64, n)` hides an index in the value,
        // and `fixed(x, xs[i])` hides one in the place count.
        IrExprKind::Fixed { x, places, .. } => first_index_in(x).or_else(|| first_index_in(places)),
        IrExprKind::Binary { lhs, rhs, .. } => first_index_in(lhs).or_else(|| first_index_in(rhs)),
        IrExprKind::If { cond, then, other } => first_index_in(cond)
            .or_else(|| first_index_in(then))
            .or_else(|| first_index_in(other)),
        IrExprKind::Call { args, .. }
        | IrExprKind::TextCall { args, .. }
        | IrExprKind::Concat(args) => args.iter().find_map(first_index_in),
        IrExprKind::Len { .. }
        | IrExprKind::ConstF64(_)
        | IrExprKind::ConstStr(_)
        | IrExprKind::ConstI32(_)
        | IrExprKind::ConstBool(_)
        | IrExprKind::Var(_) => None,
    }
}

/// The names this body declares as lists, in order. Every other array in it is a parameter.
///
/// Three readers: the backend, which reads the two kinds of array differently; the typechecker,
/// because a body that makes a list needs the `!`; and [`module_can_run_out_of_memory`]. A name
/// is a list everywhere or nowhere it is an array: a parameter is in scope in the whole body, and
/// nothing may take its name.
pub fn lists(body: &[IrStmt]) -> Vec<&str> {
    let mut out = Vec::new();
    for s in body {
        match s {
            IrStmt::NewList { to, .. } => match to {
                IrListTo::Let { name, .. } => out.push(name.as_str()),
                IrListTo::Assign(_) | IrListTo::Return => {}
            },
            // The lists that a function gave. Whatever else is received is no array.
            IrStmt::CallMany { dest, .. } => match dest {
                IrManyDest::Let(names) => out.extend(
                    names
                        .iter()
                        .flatten()
                        .filter(|(_, ty)| matches!(ty, IrType::Array(_)))
                        .map(|(name, _)| name.as_str()),
                ),
                IrManyDest::Return => {}
            },
            IrStmt::TryCall { dest, ty, .. } => match dest {
                IrTryDest::Let { name, .. } => {
                    if matches!(ty, IrType::Array(_)) {
                        out.push(name.as_str());
                    }
                }
                IrTryDest::Assign(_)
                | IrTryDest::AssignOut(_)
                | IrTryDest::Return
                | IrTryDest::Nothing => {}
            },
            IrStmt::If { body, other, .. } => {
                out.extend(lists(body));
                out.extend(lists(other));
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } => out.extend(lists(body)),
            IrStmt::SetElem { .. }
            | IrStmt::ResultLen(_)
            | IrStmt::ResultSet { .. }
            | IrStmt::Let { .. }
            | IrStmt::Assign { .. }
            | IrStmt::AssignOut { .. }
            | IrStmt::Push { .. }
            | IrStmt::Return(_)
            | IrStmt::ReturnMany(_)
            | IrStmt::ReturnNothing
            | IrStmt::Break
            | IrStmt::Fail(_) => {}
        }
    }
    out
}

/// Is there a `push` in this module? Then its lists carry a capacity beside the length.
pub fn module_pushes(module: &IrModule) -> bool {
    has_statement(module, |s| matches!(s, IrStmt::Push { .. }))
}

/// Does this module put positions in order? Then it carries the code that does.
pub fn module_orders(module: &IrModule) -> bool {
    has_statement(module, |s| {
        matches!(
            s,
            IrStmt::NewList {
                from: IrListFrom::Positions { .. },
                ..
            }
        )
    })
}

fn has_statement(module: &IrModule, wanted: fn(&IrStmt) -> bool) -> bool {
    fn found(body: &[IrStmt], wanted: fn(&IrStmt) -> bool) -> bool {
        body.iter().any(|s| match s {
            _ if wanted(s) => true,
            IrStmt::If { body, other, .. } => found(body, wanted) || found(other, wanted),
            IrStmt::While { body, .. } | IrStmt::For { body, .. } => found(body, wanted),
            IrStmt::NewList { .. }
            | IrStmt::Push { .. }
            | IrStmt::SetElem { .. }
            | IrStmt::ResultLen(_)
            | IrStmt::ResultSet { .. }
            | IrStmt::Let { .. }
            | IrStmt::Assign { .. }
            | IrStmt::AssignOut { .. }
            | IrStmt::TryCall { .. }
            | IrStmt::CallMany { .. }
            | IrStmt::Return(_)
            | IrStmt::ReturnMany(_)
            | IrStmt::ReturnNothing
            | IrStmt::Break
            | IrStmt::Fail(_) => false,
        })
    }
    module.functions.iter().any(|f| found(&f.body, wanted))
}

impl IrFunction {
    /// Of the two ways to return an array, is this the one that declares a length with
    /// `result <n>` and writes the elements? The other ends every path with a `return`.
    pub fn fills_result(&self) -> bool {
        self.body.iter().any(|s| matches!(s, IrStmt::ResultLen(_)))
    }
}

/// The functions whose array is a LIST, handed to the caller (SPEC-module-lists §2.3): every one
/// but an export that fills the host's buffer in place and that nothing in the module calls.
///
/// A backend owes such a function's caller a list of its own, even when the function returns its
/// parameter.
pub fn list_makers(module: &IrModule) -> BTreeSet<&str> {
    fn received<'a>(body: &'a [IrStmt], out: &mut BTreeSet<&'a str>) {
        for s in body {
            match s {
                IrStmt::TryCall { callee, ty, .. } => {
                    if matches!(ty, IrType::Array(_)) {
                        out.insert(callee);
                    }
                }
                IrStmt::If { body, other, .. } => {
                    received(body, out);
                    received(other, out);
                }
                IrStmt::While { body, .. } | IrStmt::For { body, .. } => received(body, out),
                IrStmt::NewList { .. }
                | IrStmt::SetElem { .. }
                | IrStmt::ResultLen(_)
                | IrStmt::ResultSet { .. }
                | IrStmt::Let { .. }
                | IrStmt::Assign { .. }
                | IrStmt::AssignOut { .. }
                | IrStmt::Push { .. }
                | IrStmt::CallMany { .. }
                | IrStmt::Return(_)
                | IrStmt::ReturnMany(_)
                | IrStmt::ReturnNothing
                | IrStmt::Break
                | IrStmt::Fail(_) => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    for f in &module.functions {
        received(&f.body, &mut out);
        if matches!(f.ret, IrType::Array(_)) && !(f.exported && f.fills_result()) {
            out.insert(&f.name);
        }
    }
    out
}

/// Can this module answer `ML_ST_OUT_OF_MEMORY`? Exactly when it makes a list. Both bindings and
/// the backend ask, so what declares the status and what can return it are one answer.
pub fn module_can_run_out_of_memory(module: &IrModule) -> bool {
    !list_makers(module).is_empty()
        || module.functions.iter().any(|f| {
            !lists(&f.body).is_empty() || f.results.iter().any(|t| matches!(t, IrType::Array(_)))
        })
}

/// The first non-ASCII string literal sitting somewhere its bytes are INSPECTED rather than
/// written out, or `None` — `SPEC-non-ascii-literals` §2.2.
///
/// # Why a walker and not a list of guarded positions
///
/// Two drafts of that SPEC put this rule at call sites, and review broke both. The first said
/// `Stmt::Return`'s arm could do it: that arm matches only the ROOT kind, so it never sees a
/// literal nested in a concatenation. The second said to copy `reject_built_string`'s call
/// sites: those six calls live in five arms, and **enumerating consume sites is the defect this
/// repository hit five times in one session** — `byte_len` missing `reject_built_string`
/// (#224), and the binding gate for `-2` being too narrow twice (#238).
///
/// So the context travels DOWN the tree instead, and the match is exhaustive: a new
/// `IrExprKind` has to answer *"is this position an output?"* or the crate does not build.
/// That is the same mechanism `Cargo.toml` documents for `wildcard_enum_match_arm`, and
/// §9-50's conclusion was that it is the only one that has ever worked here.
///
/// # What counts as an output position
///
/// Bytes the module HANDS OUT are safe: the host receives them and the contract says what
/// encoding they are. Bytes the module COMPARES are not: a C or Delphi host sending the same
/// glyphs in its ANSI code page would not match, with status 0 and no warning (§0.4).
///
/// | position | output? |
/// |---|---|
/// | the expression of a `return` | yes |
/// | a piece of a concatenation, at any depth | yes |
/// | a branch of an `if` that gives a value | as the `if` itself |
/// | the string a `byte_slice` cuts | yes — it is written out next |
/// | the operand of `byte_len` | yes — counting the module's OWN bytes |
/// | either side of `==` / `!=` | **no** |
/// | a call or `try` argument | **no** — the callee may compare it |
/// | anything else | **no** |
///
/// # What this does NOT catch
///
/// The match is exhaustive over VARIANTS, not over FIELDS: arms like `Call { args, .. }` skip
/// the rest with `..`, so a new child expression added to an existing variant would compile
/// and never be walked. That is true of every walker in this file and is not fixed here —
/// written down so the guarantee is not read as wider than it is.
pub fn non_ascii_literal_outside_output(body: &[IrStmt]) -> Option<String> {
    fn in_expr(e: &IrExpr, output: bool) -> Option<String> {
        match &e.kind {
            IrExprKind::ConstStr(s) => (!output && !s.is_ascii()).then(|| s.clone()),
            // These carry the context through: their bytes go wherever the parent's did.
            IrExprKind::Concat(pieces) => pieces.iter().find_map(|p| in_expr(p, output)),
            IrExprKind::If { cond, then, other } => in_expr(cond, false)
                .or_else(|| in_expr(then, output))
                .or_else(|| in_expr(other, output)),
            IrExprKind::ByteLen(operand) => in_expr(operand, true),
            IrExprKind::ByteSlice { s, from, to } => in_expr(s, true)
                .or_else(|| in_expr(from, false))
                .or_else(|| in_expr(to, false)),
            // `fixed` MAKES bytes rather than carrying any: every byte it writes is `-`, `.`,
            // a digit or, for `grouped`, a `,` (`SPEC-fixed-decimals` §2.1), so no literal can reach the output
            // through it. Both children are numeric, and both are inspected — `false`.
            IrExprKind::Fixed { x, places, .. } => {
                in_expr(x, false).or_else(|| in_expr(places, false))
            }
            // …and these do not. A comparison inspects; a call hands the bytes to code this
            // walker is not looking at.
            IrExprKind::Binary { lhs, rhs, .. } => {
                in_expr(lhs, false).or_else(|| in_expr(rhs, false))
            }
            // What a text function returns is written out, but what it is GIVEN it may compare.
            IrExprKind::Call { args, .. } | IrExprKind::TextCall { args, .. } => {
                args.iter().find_map(|a| in_expr(a, false))
            }
            // These two INHERIT rather than reset. No `ConstStr` can reach either today — a
            // cast's operand is an `i32` and a negation's is numeric — so it makes no
            // difference to any program that compiles. It is written this way because the
            // alternative is wrong for a reason that would be invisible: dropping `Return`'s
            // `true` here would silently refuse a literal the SPEC allows, the day a cast or
            // a unary operator gains a string operand. Review named it.
            IrExprKind::Unary { operand, .. } | IrExprKind::Cast { operand, .. } => {
                in_expr(operand, output)
            }
            IrExprKind::Index { index, .. } => in_expr(index, false),
            IrExprKind::Len { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Var(_) => None,
        }
    }
    body.iter().find_map(|s| match s {
        IrStmt::If { cond, body, other } => in_expr(cond, false)
            .or_else(|| non_ascii_literal_outside_output(body))
            .or_else(|| non_ascii_literal_outside_output(other)),
        IrStmt::While { cond, body } => {
            in_expr(cond, false).or_else(|| non_ascii_literal_outside_output(body))
        }
        IrStmt::For { from, to, body, .. } => in_expr(from, false)
            .or_else(|| in_expr(to, false))
            .or_else(|| non_ascii_literal_outside_output(body)),
        // The one output position. Everything else either inspects the bytes or hands them
        // somewhere this walker cannot follow.
        IrStmt::Return(e) => in_expr(e, true),
        IrStmt::ResultSet { index, value } | IrStmt::SetElem { index, value, .. } => {
            in_expr(index, false).or_else(|| in_expr(value, false))
        }
        IrStmt::NewList { from, .. } => from.exprs().find_map(|e| in_expr(e, false)),
        IrStmt::ResultLen(e)
        | IrStmt::Let { value: e, .. }
        | IrStmt::Assign { value: e, .. }
        | IrStmt::AssignOut { value: e, .. }
        | IrStmt::Push { value: e, .. } => in_expr(e, false),
        // Several results are scalars, so `return (…)` is not an output position for text: a
        // literal inside it is an operand of a comparison or an argument.
        IrStmt::TryCall { args, .. } | IrStmt::CallMany { args, .. } | IrStmt::ReturnMany(args) => {
            args.iter().find_map(|a| in_expr(a, false))
        }
        IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => None,
    })
}

/// Can anything in this body answer `ML_ST_INDEX_OUT_OF_RANGE`?
///
/// The bindings ask this to decide whether to declare the constant, and the header's own rule
/// is that a host must never retype a number the bindings did not promise. So the question has
/// to be *"can this module produce -2"* — not a stand-in for it.
///
/// It was a stand-in twice. `header.rs` asked "does it index an array", which stopped being
/// the same question when a span gained the same status; widening it to "…or compares a span"
/// still missed two more. Measured, each time by building a module and reading its `.h`:
///
/// | construct | emits -2 at |
/// |---|---|
/// | `xs[i]` read | the `Index` arm of `emit_expr` |
/// | `result[i] = v` | the `ResultSet` bounds check |
/// | `byte_slice(..) == ..` | the span comparison lowering |
/// | `return byte_slice(..)` | `emit_concat_return`'s `ml_sublen` bail |
/// | `fixed(x, n)` | `emit_concat_return`'s `ml_fixlen` bail |
///
/// **Exhaustive on purpose.** A new IR variant that can bail with `-2` has to answer here or
/// the crate does not build — which is the only mechanism that has ever worked for this
/// (`Cargo.toml`'s note on `wildcard_enum_match_arm`). A list in a comment would not.
pub fn can_fail_out_of_range(body: &[IrStmt]) -> bool {
    fn in_expr(e: &IrExpr) -> bool {
        match &e.kind {
            // Both of these carry a bounds check wherever they are lowered.
            IrExprKind::Index { .. } | IrExprKind::ByteSlice { .. } => true,
            // `fixed` is here for a DIFFERENT reason than the two above, and that is why it
            // is its own arm: nothing about it is an index. It reports `-2` for the three
            // conditions `SPEC-fixed-decimals` §2.4 lists — a NaN or infinite `x`, a
            // non-literal `places` outside 0..=9, and a scaled value past i64 — because a
            // new reserved status would drag in the documentation and guard cost #238
            // measured. The status is shared; the reason a host sees it is not.
            IrExprKind::Fixed { .. } => true,
            IrExprKind::Unary { operand, .. }
            | IrExprKind::Cast { operand, .. }
            | IrExprKind::ByteLen(operand) => in_expr(operand),
            IrExprKind::Binary { lhs, rhs, .. } => in_expr(lhs) || in_expr(rhs),
            IrExprKind::If { cond, then, other } => {
                in_expr(cond) || in_expr(then) || in_expr(other)
            }
            IrExprKind::Call { args, .. }
            | IrExprKind::TextCall { args, .. }
            | IrExprKind::Concat(args) => args.iter().any(in_expr),
            IrExprKind::Len { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstStr(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Var(_) => false,
        }
    }
    body.iter().any(|s| match s {
        IrStmt::If { cond, body, other } => {
            in_expr(cond) || can_fail_out_of_range(body) || can_fail_out_of_range(other)
        }
        IrStmt::While { cond, body } => in_expr(cond) || can_fail_out_of_range(body),
        IrStmt::For { from, to, body, .. } => {
            in_expr(from) || in_expr(to) || can_fail_out_of_range(body)
        }
        // The write itself is bounds-checked against the DECLARED length, so it can bail even
        // when neither subexpression can. This is the case `SPEC-array-return` named as THE
        // example, and the binding gate missed it for as long as the gate asked about indexing
        // an INPUT array.
        IrStmt::ResultSet { .. } | IrStmt::SetElem { .. } => true,
        IrStmt::NewList { from, .. } => {
            let outside = match from {
                IrListFrom::Part { .. } => true,
                IrListFrom::Positions { keys, .. } => keys.len() > 1,
                IrListFrom::Fill { .. } | IrListFrom::Copy(_) => false,
            };
            outside || from.exprs().any(in_expr)
        }
        IrStmt::ResultLen(e)
        | IrStmt::Return(e)
        | IrStmt::Let { value: e, .. }
        | IrStmt::Assign { value: e, .. }
        | IrStmt::AssignOut { value: e, .. }
        | IrStmt::Push { value: e, .. } => in_expr(e),
        IrStmt::TryCall { args, .. } | IrStmt::CallMany { args, .. } | IrStmt::ReturnMany(args) => {
            args.iter().any(in_expr)
        }
        IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => false,
    })
}

/// Can this body return `ML_ST_OVERFLOW` — does it hold a checked operation?
///
/// `SPEC-checked-arithmetic` §2.1: i32 `+ - * /` and unary `-`, and `f64 as i32`; and the length
/// of a text joined from pieces whose length the source does not bound. `%` is not here
/// (DP-O5 — `i32::MIN % -1` is 0, which exists). The caller asks only about FALLIBLE
/// bodies: an infallible one lowers the same operators wrapping. Exhaustive over the IR for
/// the reason [`can_fail_out_of_range`] is — a gate that asks a narrower question lets a
/// module return a status its bindings never name (#238).
pub fn can_fail_overflow(body: &[IrStmt]) -> bool {
    fn in_expr(e: &IrExpr) -> bool {
        match &e.kind {
            IrExprKind::Binary { op, lhs, rhs } => {
                let checked = lhs.ty == IrType::I32
                    && match op {
                        IrBinOp::Add | IrBinOp::Sub | IrBinOp::Mul | IrBinOp::Div => true,
                        IrBinOp::Rem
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
                    };
                checked || in_expr(lhs) || in_expr(rhs)
            }
            IrExprKind::Unary { op, operand } => {
                (matches!(op, IrUnOp::Neg) && operand.ty == IrType::I32) || in_expr(operand)
            }
            IrExprKind::Cast { to, operand } => {
                (*to == IrType::I32 && operand.ty == IrType::F64) || in_expr(operand)
            }
            IrExprKind::If { cond, then, other } => {
                in_expr(cond) || in_expr(then) || in_expr(other)
            }
            IrExprKind::ByteLen(operand) => in_expr(operand),
            IrExprKind::Index { index, .. } => in_expr(index),
            IrExprKind::ByteSlice { s, from, to } => in_expr(s) || in_expr(from) || in_expr(to),
            IrExprKind::Fixed { x, places, .. } => in_expr(x) || in_expr(places),
            // The called text plus this one's NUL.
            IrExprKind::TextCall { .. } => true,
            IrExprKind::Concat(args) => args.iter().any(|a| of_any_length(a) || in_expr(a)),
            IrExprKind::Call { args, .. } => args.iter().any(in_expr),
            IrExprKind::Len { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstStr(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Var(_) => false,
        }
    }
    /// A piece as long as the host makes it. A chain has 63 pieces at most, so the ones the
    /// source bounds — a literal, a number — cannot add up to 2 GB.
    fn of_any_length(piece: &IrExpr) -> bool {
        match &piece.kind {
            IrExprKind::Var(_)
            | IrExprKind::ByteSlice { .. }
            | IrExprKind::TextCall { .. }
            | IrExprKind::Concat(_) => true,
            IrExprKind::If { then, other, .. } => of_any_length(then) || of_any_length(other),
            IrExprKind::ConstStr(_)
            | IrExprKind::Cast { .. }
            | IrExprKind::Fixed { .. }
            | IrExprKind::Binary { .. }
            | IrExprKind::Unary { .. }
            | IrExprKind::ByteLen(_)
            | IrExprKind::Index { .. }
            | IrExprKind::Len { .. }
            | IrExprKind::Call { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_) => false,
        }
    }
    body.iter().any(|s| match s {
        IrStmt::If { cond, body, other } => {
            in_expr(cond) || can_fail_overflow(body) || can_fail_overflow(other)
        }
        IrStmt::While { cond, body } => in_expr(cond) || can_fail_overflow(body),
        IrStmt::For { from, to, body, .. } => {
            in_expr(from) || in_expr(to) || can_fail_overflow(body)
        }
        IrStmt::ResultSet { index, value } | IrStmt::SetElem { index, value, .. } => {
            in_expr(index) || in_expr(value)
        }
        IrStmt::NewList { from, .. } => from.exprs().any(in_expr),
        // A span returned alone is written by the emitter of joined texts, NUL and all. One that
        // is compared is not, so this is asked here and not in `in_expr`.
        IrStmt::Return(e) => matches!(e.kind, IrExprKind::ByteSlice { .. }) || in_expr(e),
        IrStmt::ResultLen(e)
        | IrStmt::Let { value: e, .. }
        | IrStmt::Assign { value: e, .. }
        | IrStmt::AssignOut { value: e, .. }
        | IrStmt::Push { value: e, .. } => in_expr(e),
        IrStmt::TryCall { args, .. } | IrStmt::CallMany { args, .. } | IrStmt::ReturnMany(args) => {
            args.iter().any(in_expr)
        }
        IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => false,
    })
}

/// The functions a body calls WITHOUT `try`, in order, with repeats: from inside an expression,
/// or by receiving or returning several results.
///
/// These are the only calls to INFALLIBLE functions: calling a fallible one takes a `try`
/// statement, whose callee is not listed here — but whose arguments are walked, because a
/// helper call can sit inside them. A text call is the same: every text function counts as
/// fallible ([`IrFunction::fallible`]). Built-in rounders are `Call`s too; they name no module
/// function, so a lookup by name simply misses them.
pub fn infallible_callees(body: &[IrStmt]) -> Vec<&str> {
    fn in_expr<'a>(e: &'a IrExpr, out: &mut Vec<&'a str>) {
        match &e.kind {
            IrExprKind::Call { name, args } => {
                out.push(name.as_str());
                args.iter().for_each(|a| in_expr(a, out));
            }
            IrExprKind::TextCall { args, .. } | IrExprKind::Concat(args) => {
                args.iter().for_each(|a| in_expr(a, out))
            }
            IrExprKind::Binary { lhs, rhs, .. } => {
                in_expr(lhs, out);
                in_expr(rhs, out);
            }
            IrExprKind::If { cond, then, other } => {
                in_expr(cond, out);
                in_expr(then, out);
                in_expr(other, out);
            }
            IrExprKind::Unary { operand, .. }
            | IrExprKind::Cast { operand, .. }
            | IrExprKind::ByteLen(operand) => in_expr(operand, out),
            IrExprKind::Index { index, .. } => in_expr(index, out),
            IrExprKind::ByteSlice { s, from, to } => {
                in_expr(s, out);
                in_expr(from, out);
                in_expr(to, out);
            }
            IrExprKind::Fixed { x, places, .. } => {
                in_expr(x, out);
                in_expr(places, out);
            }
            IrExprKind::Len { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstStr(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Var(_) => {}
        }
    }
    fn in_stmts<'a>(body: &'a [IrStmt], out: &mut Vec<&'a str>) {
        for s in body {
            match s {
                IrStmt::If { cond, body, other } => {
                    in_expr(cond, out);
                    in_stmts(body, out);
                    in_stmts(other, out);
                }
                IrStmt::While { cond, body } => {
                    in_expr(cond, out);
                    in_stmts(body, out);
                }
                IrStmt::For { from, to, body, .. } => {
                    in_expr(from, out);
                    in_expr(to, out);
                    in_stmts(body, out);
                }
                IrStmt::ResultSet { index, value } | IrStmt::SetElem { index, value, .. } => {
                    in_expr(index, out);
                    in_expr(value, out);
                }
                IrStmt::NewList { from, .. } => from.exprs().for_each(|e| in_expr(e, out)),
                IrStmt::ResultLen(e)
                | IrStmt::Return(e)
                | IrStmt::Let { value: e, .. }
                | IrStmt::Assign { value: e, .. }
                | IrStmt::AssignOut { value: e, .. }
                | IrStmt::Push { value: e, .. } => in_expr(e, out),
                IrStmt::TryCall { args, .. } | IrStmt::ReturnMany(args) => {
                    args.iter().for_each(|a| in_expr(a, out))
                }
                IrStmt::CallMany {
                    tried,
                    callee,
                    args,
                    ..
                } => {
                    if !tried {
                        out.push(callee.as_str());
                    }
                    args.iter().for_each(|a| in_expr(a, out));
                }
                IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => {}
            }
        }
    }
    let mut out = Vec::new();
    in_stmts(body, &mut out);
    out
}

/// The infallible functions whose arithmetic a fallible body executes and that can overflow —
/// `SPEC-helper-check-propagation` §2.5 (DP-P6). **One set, three readers**: codegen gives each
/// member a checked copy and calls it from fallible bodies, and both bindings declare
/// `ML_ST_OVERFLOW` through [`module_can_fail_overflow`], which asks this set. Two walks would be
/// two answers, and the prototype measured what that costs: the module returned `-3` through a
/// helper while neither binding named it (#238's defect, one hop further out).
///
/// A member is (1) reached from a fallible body through calls into infallible functions —
/// exported ones included (DP-P2): `export` decides host visibility, not internal meaning — and
/// (2) able to overflow in its own body or in an infallible function it calls. The call graph
/// is acyclic (recursion is rejected, SPEC-calls), so both walks terminate.
pub fn checked_helpers(module: &IrModule) -> BTreeSet<String> {
    let infallible: BTreeMap<&str, &IrFunction> = module
        .functions
        .iter()
        .filter(|f| !f.fallible)
        .map(|f| (f.name.as_str(), f))
        .collect();

    // (2) Can this infallible function overflow, itself or below? Memoised over the DAG.
    fn can<'a>(
        name: &'a str,
        infallible: &BTreeMap<&'a str, &'a IrFunction>,
        memo: &mut BTreeMap<&'a str, bool>,
    ) -> bool {
        if let Some(&v) = memo.get(name) {
            return v;
        }
        let Some(f) = infallible.get(name) else {
            return false;
        };
        let v = can_fail_overflow(&f.body)
            || infallible_callees(&f.body)
                .into_iter()
                .any(|c| can(c, infallible, memo));
        memo.insert(name, v);
        v
    }

    // (1) Everything reachable from a fallible body through infallible callees.
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut stack: Vec<&str> = module
        .functions
        .iter()
        .filter(|f| f.fallible)
        .flat_map(|f| infallible_callees(&f.body))
        .collect();
    while let Some(name) = stack.pop() {
        if let Some(f) = infallible.get(name) {
            if reached.insert(name) {
                stack.extend(infallible_callees(&f.body));
            }
        }
    }

    let mut memo = BTreeMap::new();
    reached
        .into_iter()
        .filter(|name| can(name, &infallible, &mut memo))
        .map(str::to_string)
        .collect()
}

/// Can this module return `ML_ST_OVERFLOW`? A fallible body holds a checked operation of its own,
/// or calls a member of [`checked_helpers`] — the only two places `-3` comes from. The bindings'
/// one predicate (SPEC-helper-check-propagation §2.5). A `try` callee needs no walk: it is a
/// fallible function, so its own body is one of the bodies asked.
pub fn module_can_fail_overflow(module: &IrModule) -> bool {
    let checked = checked_helpers(module);
    module.functions.iter().filter(|f| f.fallible).any(|f| {
        can_fail_overflow(&f.body)
            || infallible_callees(&f.body)
                .into_iter()
                .any(|c| checked.contains(c))
    })
}

/// The infallible functions with no loop: no `while` and no `for` in their body, and none in any
/// module function they call (`SPEC-wide-intermediates` §2.1, DP-W2). Recursion is rejected, so
/// such a call terminates — a `for` ends too, but after up to 2^32 passes, so it is counted with
/// `while` (SPEC-for-range §2.2); a name that is not a module function is a built-in rounder, which
/// terminates too.
///
/// A call to one of these — with no string argument — may be a leaf of a pure arithmetic tree:
/// it cannot run forever, and under helper check propagation it can fail only with `-3`, so
/// deferring the tree's own check past it changes nothing a host can observe. The string
/// condition is the caller's to check (codegen): a callee that takes a string runs `==` or
/// `byte_len` over it, loops bounded only by the host's NUL contract.
pub fn loop_free_functions(module: &IrModule) -> BTreeSet<String> {
    fn has_while(body: &[IrStmt]) -> bool {
        body.iter().any(|s| match s {
            // Making a list walks it, and so does growing one. Not that either can stand here: both
            // take a `!`.
            IrStmt::While { .. }
            | IrStmt::For { .. }
            | IrStmt::NewList { .. }
            | IrStmt::Push { .. } => true,
            IrStmt::If { body, other, .. } => has_while(body) || has_while(other),
            IrStmt::ResultSet { .. }
            | IrStmt::SetElem { .. }
            | IrStmt::ResultLen(_)
            | IrStmt::Return(_)
            | IrStmt::Let { .. }
            | IrStmt::Assign { .. }
            | IrStmt::AssignOut { .. }
            | IrStmt::TryCall { .. }
            | IrStmt::CallMany { .. }
            | IrStmt::ReturnMany(_)
            | IrStmt::Fail(_)
            | IrStmt::ReturnNothing
            | IrStmt::Break => false,
        })
    }
    let names: BTreeSet<&str> = module.functions.iter().map(|f| f.name.as_str()).collect();
    let mut free: BTreeSet<String> = BTreeSet::new();
    // Fixed point over the DAG: a function joins once every module function it calls has.
    loop {
        let before = free.len();
        for f in module.functions.iter().filter(|f| !f.fallible) {
            if free.contains(&f.name) || has_while(&f.body) {
                continue;
            }
            if infallible_callees(&f.body)
                .into_iter()
                .all(|c| free.contains(c) || !names.contains(c))
            {
                free.insert(f.name.clone());
            }
        }
        if free.len() == before {
            return free;
        }
    }
}

/// Does this body compare a span anywhere? — `SPEC-string-slice-compare` DP-C2.
///
/// The companion to [`first_index`], and it exists for the same stated reason: `check_expr`
/// cannot see the signature, so the question "may this function fail?" is a walk over the
/// finished body. A span outside the string is `ML_ST_INDEX_OUT_OF_RANGE`, and D17 only gives
/// a function a status when its signature says `!`.
///
/// Does this module RETURN any byte outside ASCII?
///
/// Only a returned literal can put one there (`SPEC-non-ascii-literals` §2.1 refuses every
/// other position), so this asks exactly that.
///
/// **It lives here because it has three consumers**, and they must not be able to disagree:
/// the C header and the Delphi unit each carry a one-line UTF-8 notice when it is true
/// (#238 — a binding names what the module can do), and since 2026-09-15 the interface
/// manifest carries `utf8=1` (`SPEC-iface-hash` §2.1). That third consumer is why it moved
/// out of `header.rs`; `can_fail_out_of_range` two functions up made the same move for the
/// same reason.
///
/// A module with no such literal is unchanged in all three places — which matters more here
/// than in the bindings, because in the manifest "unchanged" is what keeps an ASCII module's
/// fingerprint stable across this very change.
/// **The question is whether the bytes LEAVE, not whether the literal exists.** The first
/// version of this walker asked the second, and over-answered: measured 2026-09-15,
/// `export fn f() -> i32 { return byte_len("승인") }` returns the integer 6 — not one byte of
/// UTF-8 crosses the boundary — and its `.h` claimed "This module RETURNS UTF-8 bytes" twice.
/// Harmless while the notice was only prose; not harmless once the manifest reads the same
/// walker, because then that module's fingerprint moves for a contract that did not change.
/// So the walk carries an `output` flag, exactly as [`non_ascii_literal_outside_output`] does.
///
/// The two walkers ask opposite questions and so they disagree on one arm, deliberately:
/// `byte_len`'s operand is a LEGAL place for a non-ASCII literal (the other walker says
/// `true` there) and is NOT a place bytes escape from (this one says `false`). Counting is
/// not copying.
pub fn returns_non_ascii_bytes(module: &IrModule) -> bool {
    fn in_expr(e: &IrExpr, output: bool) -> bool {
        match &e.kind {
            IrExprKind::ConstStr(s) => output && !s.is_ascii(),
            // These carry the context: their bytes go wherever the parent's did.
            IrExprKind::Concat(pieces) => pieces.iter().any(|p| in_expr(p, output)),
            IrExprKind::If { cond, then, other } => {
                in_expr(cond, false) || in_expr(then, output) || in_expr(other, output)
            }
            IrExprKind::Unary { operand, .. } | IrExprKind::Cast { operand, .. } => {
                in_expr(operand, output)
            }
            // A span's SOURCE is copied out; its offsets are arithmetic.
            IrExprKind::ByteSlice { s, from, to } => {
                in_expr(s, output) || in_expr(from, false) || in_expr(to, false)
            }
            // `byte_len` COUNTS its operand and yields an i32. Nothing of it is written to
            // the caller's buffer — this arm is the defect above.
            IrExprKind::ByteLen(operand) => in_expr(operand, false),
            // `fixed` emits only `-`, `.` and `0`-`9` (`SPEC-fixed-decimals` §2.1), so it
            // cannot carry a literal's bytes out however its children are written.
            IrExprKind::Fixed { x, places, .. } => in_expr(x, false) || in_expr(places, false),
            IrExprKind::Binary { lhs, rhs, .. } => in_expr(lhs, false) || in_expr(rhs, false),
            // The callee's own `return` is walked with the callee, so what a text function
            // writes is counted there.
            IrExprKind::Call { args, .. } | IrExprKind::TextCall { args, .. } => {
                args.iter().any(|a| in_expr(a, false))
            }
            IrExprKind::Index { index, .. } => in_expr(index, false),
            IrExprKind::Len { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Var(_) => false,
        }
    }
    fn in_stmts(stmts: &[IrStmt]) -> bool {
        stmts.iter().any(|s| match s {
            IrStmt::If { cond, body, other } => {
                in_expr(cond, false) || in_stmts(body) || in_stmts(other)
            }
            IrStmt::While { cond, body } => in_expr(cond, false) || in_stmts(body),
            IrStmt::For { from, to, body, .. } => {
                in_expr(from, false) || in_expr(to, false) || in_stmts(body)
            }
            // The one statement whose expression reaches a host. An internal function's
            // `return` counts too: a caller can propagate it out with `try`.
            IrStmt::Return(e) => in_expr(e, true),
            // An array return writes SCALARS, so nothing textual leaves through `result`.
            IrStmt::ResultLen(e) => in_expr(e, false),
            IrStmt::ResultSet { index, value } | IrStmt::SetElem { index, value, .. } => {
                in_expr(index, false) || in_expr(value, false)
            }
            IrStmt::NewList { from, .. } => from.exprs().any(|e| in_expr(e, false)),
            // An `out` parameter is a scalar today (`SPEC-out-params`: no `out string`), so
            // this is `false` for the same reason. Spelled rather than merged above, because
            // the day `out string` exists this arm has to change and the merge would hide it.
            IrStmt::AssignOut { value: e, .. } => in_expr(e, false),
            IrStmt::Let { value: e, .. }
            | IrStmt::Assign { value: e, .. }
            | IrStmt::Push { value: e, .. } => in_expr(e, false),
            IrStmt::TryCall { args, .. }
            | IrStmt::CallMany { args, .. }
            | IrStmt::ReturnMany(args) => args.iter().any(|a| in_expr(a, false)),
            IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => false,
        })
    }
    module.functions.iter().any(|f| in_stmts(&f.body))
}

/// Only an EQUALITY whose operand is a span counts. A span in a `return` is a text's business:
/// an export that returns text is `!` whatever it does, and for an internal function
/// [`piece_that_can_fail`] asks.
pub fn compares_a_span(body: &[IrStmt]) -> bool {
    fn in_expr(e: &IrExpr) -> bool {
        match &e.kind {
            IrExprKind::Binary { op, lhs, rhs } => {
                (matches!(op, IrBinOp::Eq | IrBinOp::Ne)
                    && (matches!(lhs.kind, IrExprKind::ByteSlice { .. })
                        || matches!(rhs.kind, IrExprKind::ByteSlice { .. })))
                    || in_expr(lhs)
                    || in_expr(rhs)
            }
            IrExprKind::Unary { operand, .. }
            | IrExprKind::Cast { operand, .. }
            | IrExprKind::ByteLen(operand) => in_expr(operand),
            IrExprKind::If { cond, then, other } => {
                in_expr(cond) || in_expr(then) || in_expr(other)
            }
            IrExprKind::ByteSlice { s, from, to } => in_expr(s) || in_expr(from) || in_expr(to),
            // A span cannot be an argument to `fixed` — both parameters are numeric — but the
            // children are walked anyway, because this walker's job is to find a comparison
            // ANYWHERE beneath, and "no span can reach here" is a fact about today's
            // signature rather than about the node.
            IrExprKind::Fixed { x, places, .. } => in_expr(x) || in_expr(places),
            IrExprKind::Index { index, .. } => in_expr(index),
            IrExprKind::Call { args, .. }
            | IrExprKind::TextCall { args, .. }
            | IrExprKind::Concat(args) => args.iter().any(in_expr),
            IrExprKind::Len { .. }
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstStr(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Var(_) => false,
        }
    }
    body.iter().any(|s| match s {
        IrStmt::If { cond, body, other } => {
            in_expr(cond) || compares_a_span(body) || compares_a_span(other)
        }
        IrStmt::While { cond, body } => in_expr(cond) || compares_a_span(body),
        IrStmt::For { from, to, body, .. } => in_expr(from) || in_expr(to) || compares_a_span(body),
        IrStmt::ResultSet { index, value } | IrStmt::SetElem { index, value, .. } => {
            in_expr(index) || in_expr(value)
        }
        IrStmt::NewList { from, .. } => from.exprs().any(in_expr),
        IrStmt::ResultLen(e)
        | IrStmt::Return(e)
        | IrStmt::Let { value: e, .. }
        | IrStmt::Assign { value: e, .. }
        | IrStmt::AssignOut { value: e, .. }
        | IrStmt::Push { value: e, .. } => in_expr(e),
        IrStmt::TryCall { args, .. } | IrStmt::CallMany { args, .. } | IrStmt::ReturnMany(args) => {
            args.iter().any(in_expr)
        }
        IrStmt::Fail(_) | IrStmt::ReturnNothing | IrStmt::Break => false,
    })
}

/// The expressions this body returns, wherever the `return` stands.
fn returned(body: &[IrStmt]) -> Vec<&IrExpr> {
    let mut out = Vec::new();
    for s in body {
        match s {
            IrStmt::Return(e) => out.push(e),
            IrStmt::If { body, other, .. } => {
                out.extend(returned(body));
                out.extend(returned(other));
            }
            IrStmt::While { body, .. } | IrStmt::For { body, .. } => out.extend(returned(body)),
            IrStmt::ResultLen(_)
            | IrStmt::ResultSet { .. }
            | IrStmt::NewList { .. }
            | IrStmt::SetElem { .. }
            | IrStmt::Let { .. }
            | IrStmt::Assign { .. }
            | IrStmt::AssignOut { .. }
            | IrStmt::Push { .. }
            | IrStmt::TryCall { .. }
            | IrStmt::CallMany { .. }
            | IrStmt::ReturnMany(_)
            | IrStmt::Fail(_)
            | IrStmt::ReturnNothing
            | IrStmt::Break => {}
        }
    }
    out
}

impl IrExpr {
    /// The pieces of a returned text, in source order. A text that is not a concatenation is
    /// its own only piece.
    pub fn pieces(&self) -> &[IrExpr] {
        if let IrExprKind::Concat(pieces) = &self.kind {
            return pieces;
        }
        core::slice::from_ref(self)
    }
}

/// The text functions this body calls, in order, with repeats (SPEC-text-functions). A text
/// call stands nowhere but among the pieces of a `return`, so nothing else is looked at.
pub fn text_callees(body: &[IrStmt]) -> Vec<&str> {
    let mut out = Vec::new();
    for piece in returned(body).into_iter().flat_map(IrExpr::pieces) {
        if let IrExprKind::TextCall { name, .. } = &piece.kind {
            out.push(name.as_str());
        }
    }
    out
}

/// The built-in whose text this body returns and which may have none to give: `byte_slice`,
/// `fixed` or `grouped`. A function that returns one of them needs a `!` for the reason one that
/// reads an array does (SPEC-text-functions §2.1).
pub fn piece_that_can_fail(body: &[IrStmt]) -> Option<&'static str> {
    returned(body)
        .into_iter()
        .flat_map(IrExpr::pieces)
        .find_map(|piece| match &piece.kind {
            IrExprKind::ByteSlice { .. } => Some(crate::typeck::BYTE_SLICE_BUILTIN),
            IrExprKind::Fixed { grouped, .. } => Some(if *grouped {
                crate::typeck::GROUPED_BUILTIN
            } else {
                crate::typeck::FIXED_BUILTIN
            }),
            // A callee that can fail is written with `try`, which the call itself is checked
            // for; an i32 overflow asks for no mark in any helper. And a numeric operand is
            // `first_index`'s and `compares_a_span`'s to walk. A chosen string is borrowed.
            IrExprKind::TextCall { .. }
            | IrExprKind::If { .. }
            | IrExprKind::Cast { .. }
            | IrExprKind::ConstStr(_)
            | IrExprKind::Var(_)
            | IrExprKind::Concat(_)
            | IrExprKind::Call { .. }
            | IrExprKind::Index { .. }
            | IrExprKind::Len { .. }
            | IrExprKind::ByteLen(_)
            | IrExprKind::ConstF64(_)
            | IrExprKind::ConstI32(_)
            | IrExprKind::ConstBool(_)
            | IrExprKind::Unary { .. }
            | IrExprKind::Binary { .. } => None,
        })
}

/// Whether the end of a statement list is never reached: its last statement is a `return`, a
/// `break`, (in a fallible function) a `fail`, or an `if` whose every branch ends so. An `if`
/// without an `else` can fall through, and a loop may run zero times. Of a function's own body
/// this asks whether every path returns, since a `break` never ends one. Shared by the typechecker (frontend error) and codegen (backend safety net for directly-built IR).
///
/// `while true { … }` is NOT special-cased: proving it diverges would need constant folding
/// plus divergence typing, and `while 1 == 1` would immediately fall outside whatever rule we
/// wrote (SPEC-while DP-W2).
pub fn block_always_leaves(body: &[IrStmt]) -> bool {
    body.last().is_some_and(IrStmt::is_terminator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expr() -> IrExpr {
        IrExpr {
            ty: IrType::I32,
            kind: IrExprKind::ConstI32(0),
        }
    }

    fn either(body: Vec<IrStmt>, other: Vec<IrStmt>) -> IrStmt {
        IrStmt::If {
            cond: expr(),
            body,
            other,
        }
    }

    fn try_call(dest: IrTryDest) -> IrStmt {
        IrStmt::TryCall {
            dest,
            callee: "g".into(),
            args: vec![],
            ty: IrType::I32,
        }
    }

    fn call_many(dest: IrManyDest) -> IrStmt {
        IrStmt::CallMany {
            dest,
            tried: true,
            callee: "g".into(),
            args: vec![],
            outs: vec![],
        }
    }

    /// One statement of every shape, and the answer each must give. The exhaustive `match` in
    /// `is_terminator` makes the compiler demand an arm for a NEW variant; this pins what the
    /// existing arms decide, so a flipped answer is caught here rather than in a `.dll`.
    #[test]
    fn every_statement_shape_gets_the_terminator_answer_it_should() {
        let terminating = [
            IrStmt::Return(expr()),
            IrStmt::Fail(1),
            try_call(IrTryDest::Return),
            IrStmt::ReturnNothing,
            IrStmt::Break,
            IrStmt::ReturnMany(vec![expr(), expr()]),
            call_many(IrManyDest::Return),
            either(vec![IrStmt::Return(expr())], vec![IrStmt::Fail(1)]),
            // `else if … else`
            either(
                vec![IrStmt::Fail(1)],
                vec![either(
                    vec![IrStmt::Return(expr())],
                    vec![IrStmt::Return(expr())],
                )],
            ),
        ];
        for s in &terminating {
            assert!(s.is_terminator(), "{s:?} ends its block");
        }

        let falls_through = [
            // Even with a body that returns: the `if` itself can be skipped.
            either(vec![IrStmt::Return(expr())], vec![]),
            either(vec![], vec![IrStmt::Return(expr())]),
            either(
                vec![IrStmt::Return(expr())],
                vec![either(vec![IrStmt::Return(expr())], vec![])],
            ),
            IrStmt::While {
                cond: expr(),
                body: vec![IrStmt::Return(expr())],
            },
            // One that ends early goes on after it, and no function ends there.
            IrStmt::While {
                cond: expr(),
                body: vec![IrStmt::Break],
            },
            IrStmt::Let {
                name: "x".into(),
                value: expr(),
                mutable: false,
            },
            IrStmt::Assign {
                name: "x".into(),
                value: expr(),
            },
            IrStmt::AssignOut {
                name: "o".into(),
                value: expr(),
            },
            try_call(IrTryDest::Let {
                name: "x".into(),
                mutable: false,
            }),
            try_call(IrTryDest::Assign("x".into())),
            try_call(IrTryDest::AssignOut("o".into())),
            try_call(IrTryDest::Nothing),
            call_many(IrManyDest::Let(vec![Some(("x".into(), IrType::I32)), None])),
            IrStmt::For {
                var: "i".into(),
                from: expr(),
                to: expr(),
                body: vec![IrStmt::Return(expr())],
            },
            IrStmt::NewList {
                to: IrListTo::Assign("xs".into()),
                elem: IrArrayElem::I32,
                from: IrListFrom::Copy("ys".into()),
            },
            IrStmt::NewList {
                to: IrListTo::Let {
                    name: "xs".into(),
                    mutable: false,
                },
                elem: IrArrayElem::I32,
                from: IrListFrom::Copy("ys".into()),
            },
            IrStmt::SetElem {
                name: "xs".into(),
                index: expr(),
                value: expr(),
            },
            IrStmt::Push {
                name: "xs".into(),
                value: expr(),
            },
            IrStmt::ResultLen(expr()),
            IrStmt::ResultSet {
                index: expr(),
                value: expr(),
            },
        ];
        for s in &falls_through {
            assert!(
                !s.is_terminator(),
                "{s:?} falls through to the next statement"
            );
        }
    }

    /// The shape #161 was made of: `return try` ends a block, and the two views of that
    /// question have to agree. They are one function now, and this states the agreement.
    #[test]
    fn block_always_leaves_agrees_with_the_statement_it_ends_on() {
        assert!(block_always_leaves(&[try_call(IrTryDest::Return)]));
        assert!(!block_always_leaves(&[try_call(IrTryDest::Assign(
            "x".into()
        ))]));
        assert!(!block_always_leaves(&[]));
    }
}
