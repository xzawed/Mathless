//! Generated functions, loaded and called, checked against a model this file owns
//! (SPEC-input-exploration §2.1–2.4, §2.6; SPEC-generated-outputs §2).
//!
//! Every defect closed by #360, #361 and #365 was a legal source nobody had written. This file
//! writes 400 functions per seed — `let`, assignment, `if` and `else`, bounded `while`, `for`,
//! `break`, `return`, `fail`, i32 arithmetic, `min` and `max`, an `if` that gives a value, `len`,
//! `xs[i]`, conditions, `out` parameters, `result n`, `result[i] = e`, and
//! internal helpers with several results, received with names and `_` or handed on, and text
//! functions, internal or exported, that call one another as pieces of a returned text, and
//! helpers without a result, called by `try` as a statement, and lists of i32, made, copied,
//! written into, made longer by `push`, cut, put in order, replaced, passed on, and returned, to the host or to
//! a caller in the module — builds them into one DLL, calls each 40 times, and compares everything the host can see
//! afterwards with [`Eval`], an evaluator written from `LANGUAGE.md` and `HOST_ABI.md`: status,
//! value, both outs, `*ml_needed`, and a buffer longer than `ml_cap`. What the contract does
//! not promise is not compared. Nothing here uses the compiler's parser, AST or IR: a shared
//! mistake would be invisible.
//!
//! Then the SAME functions are written again with hostile names (`xs_len`, `out_value`, `Ok`,
//! `usize`, …). A renamed source is refused by typecheck or gives the model's answer; there is
//! no third outcome.
//!
//! Legal sources alone cannot show a compiler that accepts too much, so each function with
//! `out` parameters is also written with one of their assignments removed, and must be refused
//! exactly when [`assigns_every_out`] says so.
//!
//! The one tolerated difference: `-3` where the model saw an intermediate leave i32 and still
//! reached another answer. Which trees are exact and which are checked per operator is pinned
//! by `wide_intermediates.rs` and `arithmetic_differential.rs`, and is not written a third time
//! here (DP-X4). At most half of such calls may answer `-3`, so losing wide intermediates
//! altogether is still a failure.
//!
//! What green means: these seeds found nothing on this surface. Strings a host passes in, `f64`,
//! `bool` elements and outs, calls with one result and `const` are not generated.
#![cfg(windows)]

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ml_oracle::Module;
use mlc::emit::emit_artifacts;

mod common;
use common::Rng;

/// Functions per seed and calls per function (DP-X10).
const FUNCTIONS: usize = 400;
const CALLS: usize = 40;

const FIXED_SEED: u64 = 0x4D41_5448_4C45_5353;

const INSUFFICIENT: i32 = mlc::abi::ML_ST_INSUFFICIENT_BUFFER;
const OUT_OF_RANGE: i32 = mlc::abi::ML_ST_INDEX_OUT_OF_RANGE;
const OVERFLOW: i32 = mlc::abi::ML_ST_OVERFLOW;

/// What the child leaves in everything the module may write, before each call.
const CANARY: i32 = -777;

/// Literals a source can spell. `-2147483648` cannot be (SPEC-unary U2).
const LITERALS: [i32; 13] = [
    0,
    1,
    2,
    3,
    7,
    10,
    100,
    46341,
    65536,
    i32::MAX,
    -1,
    -7,
    -i32::MAX,
];

const COMPARISONS: [&str; 6] = ["<", ">", "<=", ">=", "==", "!="];

// ---- the model: what a generated function is ----

/// Variables are numbers here; names are chosen when the source is written.
const A: usize = 0;
const B: usize = 1;
const XS: usize = 2;
const YS: usize = 3;
/// The two `out` parameters, when a function has them.
const OUT: usize = 4;
const OUTS: usize = 2;
const FIRST_LOCAL: usize = OUT + OUTS;

#[derive(Debug, Clone, PartialEq)]
enum Num {
    Lit(i32),
    Var(usize),
    Len(usize),
    At(usize, Box<Num>),
    Neg(Box<Num>),
    Bin(char, Box<Num>, Box<Num>),
    /// `min(a, b)`, or `max(a, b)` when true.
    Bound(bool, Box<Num>, Box<Num>),
    /// `if c { a } else { b }`
    Choose(Box<Cond>, Box<Num>, Box<Num>),
}

#[derive(Debug, Clone, PartialEq)]
enum Cond {
    Cmp(&'static str, Num, Num),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
    Not(Box<Cond>),
}

#[derive(Debug, Clone, PartialEq)]
enum Stmt {
    Let(usize, bool, Num),
    Set(usize, Num),
    /// With an `else` when the second block is not empty. At most one of the two leaves, unless
    /// this ends the block: what follows would be dead code, and is refused.
    If(Cond, Vec<Stmt>, Vec<Stmt>),
    /// `let mut c = 0`, then `while c < limit && extra { body; c = c + 1 }`. The body never
    /// assigns `c`, so every generated loop ends.
    While(usize, Num, Option<Cond>, Vec<Stmt>),
    /// `for v in from..to { body }`.
    For(usize, Num, Num, Vec<Stmt>),
    /// Only in a loop, and last in its block. The body of a `While` never ends with one, or with
    /// an `if` that always leaves: its step follows.
    Break,
    Return(Num),
    Fail(i32),
    /// Assign the `out` parameter with this number, `0..OUTS`.
    SetOut(usize, Num),
    /// `result n`: once, at the top level of an array-returning body.
    Length(Num),
    /// `result[index] = value`.
    Put(Num, Num),
    /// `let (v, _, …) = [try] helper(…)`.
    Receive(Vec<Option<Declared>>, Call2),
    /// `return (e, e, …)`, in a helper.
    ReturnMany(Vec<Given>),
    /// `return [try] helper(…)`, of several results or of a list.
    HandOn(Call2),
    /// `return xs`: a list, or one of the body's own arrays.
    ReturnArray(Made),
    /// `return piece + piece + …`.
    ReturnText(Vec<Piece>),
    /// `try helper(…)` alone.
    Check(Call2),
    /// `return` alone, in a helper without a result.
    Leave,
    /// `let [mut] v = [value; length]`, or a copy.
    List(usize, bool, Made),
    /// `v = …`, which gives the name another list.
    Relist(usize, Made),
    /// `v[index] = value`.
    Write(usize, Num, Num),
    /// `push(v, value)`.
    Push(usize, Num),
}

/// The number of a name, and whether it is of a list.
type Declared = (usize, bool);

/// One of several results.
#[derive(Debug, Clone, PartialEq)]
enum Given {
    Number(Num),
    /// Never by a call: a `try` stands alone.
    List(Made),
}

/// What a new list holds at first.
#[derive(Debug, Clone, PartialEq)]
enum Made {
    Fill(Num, Num),
    /// The elements of this array: a parameter or a list.
    Copy(usize),
    /// `array[from..to]`
    Part(usize, Num, Num),
    /// `positions_desc(array, …)`, or `positions_asc` where this is `false`.
    Order(bool, Vec<usize>),
    /// `try helper(…)`
    Call(Call2),
}

/// Literals a text is made of. The last is not ASCII, so it is only returned, never passed.
const TEXTS: [&str; 6] = ["", "#", " x", "a-b", "total:", "원"];
const PASSED: usize = TEXTS.len() - 1;

#[derive(Debug, Clone, PartialEq)]
enum Text {
    Lit(&'static str),
    /// The body's own string parameter.
    Own(usize),
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Text(Text),
    /// `e as string`
    Digits(Num),
    /// `grouped(e as f64, 0)`, in a body with `!`.
    Grouped(Num),
    /// `byte_slice(s, from, to)`, in a body with `!`.
    Slice(Text, Num, Num),
    /// `[try] helper(…, s)`
    Call(Call2, Text),
}

/// A call to the helper with this number: `a`, `b`, and two of the caller's arrays.
#[derive(Debug, Clone, PartialEq)]
struct Call2 {
    helper: usize,
    a: Num,
    b: Num,
    arrays: [usize; 2],
}

/// `fn h(i32, i32, [i32], [i32]) -> (i32, i32, …)`, or with a string at the end, `-> string`,
/// with or without `!`; or no result, or `-> [i32]`, or an array among several results, and always
/// the `!`. It may call the helpers with a lower
/// number, so nothing recurses. Its locals, its string and the names of its results have numbers
/// of their own in the whole function's numbering.
#[derive(Debug, Clone, PartialEq)]
struct Helper {
    fallible: bool,
    gives: Gives,
    body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
enum Gives {
    Several(Vec<Declared>),
    /// `s` is the number of its string parameter.
    Text {
        s: usize,
        exported: bool,
    },
    Nothing,
    /// A list, by `return` or by `result n`.
    List {
        exported: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Returns {
    /// `-> i32`
    Plain,
    /// `-> i32!`
    Fallible,
    /// `-> [i32]!`, with `result n`
    Array,
    /// `-> [i32]!`, with `return xs`
    List,
    /// `-> string!`
    Text,
}

/// `(i32, i32, [i32], [i32])`, then two `out` i32 parameters or none, returning one of
/// [`Returns`]: eight signatures, because the two ways to return an array share one.
#[derive(Debug, Clone, PartialEq)]
struct Function {
    returns: Returns,
    outs: bool,
    helpers: Vec<Helper>,
    body: Vec<Stmt>,
    vars: usize,
    /// Which of the variables are lists.
    lists: Vec<usize>,
}

// ---- the generator ----

struct Gen<'a> {
    rng: &'a mut Rng,
    returns: Returns,
    outs: bool,
    /// What this body may call.
    helpers: &'a [Helper],
    /// What this body gives when it is a helper with several results: `true` is a list.
    results: Vec<bool>,
    /// This body returns text, and this is its own string parameter if it has one.
    text: Option<Option<usize>>,
    /// This body is that of a helper without a result.
    checks: bool,
    /// `result n` has been written: from here on the body may write elements and may not fail.
    declared: bool,
    /// The `out` parameters every path to this point has assigned.
    assigned: [bool; OUTS],
    /// The expression being written may read an array. Chosen once per expression: a read can
    /// answer `-2`, so if most expressions had one, few calls would get far enough to compare.
    reads: bool,
    /// i32 variables readable here, and the ones an assignment may target.
    readable: Vec<usize>,
    mutable: Vec<usize>,
    /// How many loops stand around the statement being written.
    loops: usize,
    /// Loop counters in scope: the likeliest index to be in range.
    counters: Vec<usize>,
    /// Lists in scope, and whether they may be written into.
    lists: Vec<(usize, bool)>,
    vars: usize,
}

fn generate(rng: &mut Rng) -> Function {
    let returns = match rng.below(14) {
        0 | 1 => Returns::Plain,
        2..=4 => Returns::Fallible,
        5..=7 => Returns::Array,
        8..=10 => Returns::List,
        _ => Returns::Text,
    };
    let outs = rng.below(2) == 0;
    let mut vars = FIRST_LOCAL;
    let mut helpers = Vec::new();
    checking_helpers(rng, &mut helpers, &mut vars);
    // Before the helpers with several results or after them: either may call the other.
    let lists_first = rng.below(2) == 0;
    if lists_first {
        listing_helpers(rng, &mut helpers, &mut vars);
    }
    for _ in 0..rng.below(3) {
        let count = 2 + rng.below(2);
        let returns = *rng.pick(&[Returns::Plain, Returns::Fallible, Returns::Fallible]);
        // A list needs the `!`.
        let mut lists: Vec<bool> = (0..count)
            .map(|_| returns == Returns::Fallible && rng.below(2) == 0)
            .collect();
        // Often what one before it gives, so that it can hand that on.
        if let Some(Gives::Several(before)) = helpers.last().map(|h: &Helper| &h.gives) {
            if returns == Returns::Fallible && rng.below(3) > 0 {
                lists = before.iter().map(|(_, list)| *list).collect();
            }
        }
        let count = lists.len();
        let results: Vec<Declared> = (vars..).zip(lists).collect();
        let mut g = Gen::new(rng, returns, false, &helpers, vars + count);
        g.results = results.iter().map(|(_, list)| *list).collect();
        let mut body = g.block(3);
        body.push(g.leaves(3));
        vars = g.vars;
        helpers.push(Helper {
            fallible: returns == Returns::Fallible,
            gives: Gives::Several(results),
            body,
        });
    }
    checking_helpers(rng, &mut helpers, &mut vars);
    if !lists_first {
        listing_helpers(rng, &mut helpers, &mut vars);
    }
    if returns == Returns::Text {
        for _ in 0..1 + rng.below(3) {
            let returns = *rng.pick(&[Returns::Plain, Returns::Fallible]);
            let s = vars;
            // An export that returns text always has the `!`.
            let exported = returns == Returns::Fallible && rng.below(3) == 0;
            let mut g = Gen::new(rng, returns, false, &helpers, vars + 1);
            g.text = Some(Some(s));
            // Shallower than an export's own body: most of these should reach their text.
            let mut body = g.block(2);
            body.push(g.leaves(2));
            vars = g.vars;
            helpers.push(Helper {
                fallible: returns == Returns::Fallible,
                gives: Gives::Text { s, exported },
                body,
            });
        }
    }
    let mut g = Gen::new(rng, returns, outs, &helpers, vars);
    if returns == Returns::Text {
        g.text = Some(None);
    }
    let mut body = g.block(3);
    if returns == Returns::Array {
        let length = g.length();
        g.fill_the_result(length, &mut body);
        g.assign_missing_outs(&mut body);
    } else {
        g.assign_missing_outs(&mut body);
        body.push(g.leaves(3));
    }
    let vars = g.vars;
    let bodies = helpers.iter().map(|h| &h.body).chain([&body]);
    let lists = bodies.flat_map(|body| lists_of(body)).collect();
    Function {
        returns,
        outs,
        helpers,
        body,
        vars,
        lists,
    }
}

/// The lists a body makes, inner blocks included.
fn lists_of(body: &[Stmt]) -> Vec<usize> {
    let each = body.iter().flat_map(|s| match s {
        Stmt::List(v, ..) => vec![*v],
        Stmt::Receive(names, _) => {
            let lists = names.iter().flatten().filter(|(_, list)| *list);
            lists.map(|(v, _)| *v).collect()
        }
        Stmt::If(_, body, other) => [lists_of(body), lists_of(other)].concat(),
        Stmt::While(.., body) | Stmt::For(.., body) => lists_of(body),
        _ => Vec::new(),
    });
    each.collect()
}

/// None, one or two helpers without a result, which may call those before them.
fn checking_helpers(rng: &mut Rng, helpers: &mut Vec<Helper>, vars: &mut usize) {
    for _ in 0..rng.below(3) {
        let mut g = Gen::new(rng, Returns::Fallible, false, helpers, *vars);
        g.checks = true;
        // Shallow, as a text helper's: most of these should let the caller go on.
        let mut body = g.block(2);
        match g.rng.below(8) {
            0 | 1 => body.push(Stmt::Leave),
            2 => {
                // The success, if there is one, is a `return` in the middle.
                let cond = g.cond(1);
                let fail = Stmt::Fail(1 + g.rng.below(2) as i32);
                if g.chance(2) {
                    body.push(Stmt::If(cond, vec![Stmt::Leave], vec![fail]));
                } else {
                    body.push(Stmt::If(cond, vec![Stmt::Leave], Vec::new()));
                    body.push(fail);
                }
            }
            3 => body.extend(g.check()),
            _ => {}
        }
        *vars = g.vars;
        helpers.push(Helper {
            fallible: true,
            gives: Gives::Nothing,
            body,
        });
    }
}

/// None, one or two helpers that give a list, by `return` or by `result n`.
fn listing_helpers(rng: &mut Rng, helpers: &mut Vec<Helper>, vars: &mut usize) {
    for _ in 0..rng.below(3) {
        let returns = *rng.pick(&[Returns::Array, Returns::List]);
        let exported = rng.below(3) == 0;
        let mut g = Gen::new(rng, returns, false, helpers, *vars);
        let mut body = g.block(2);
        if returns == Returns::Array {
            // Short, because the module makes this one for real.
            let length = g.short();
            g.fill_the_result(length, &mut body);
        } else {
            body.push(g.leaves(2));
        }
        *vars = g.vars;
        helpers.push(Helper {
            fallible: true,
            gives: Gives::List { exported },
            body,
        });
    }
}

/// The value of a literal, which is all the compiler knows about a bound without running it.
fn known(e: &Num) -> Option<i32> {
    match e {
        Num::Lit(k) => Some(*k),
        Num::Neg(x) => known(x).map(i32::wrapping_neg),
        _ => None,
    }
}

impl<'a> Gen<'a> {
    fn new(
        rng: &'a mut Rng,
        returns: Returns,
        outs: bool,
        helpers: &'a [Helper],
        vars: usize,
    ) -> Self {
        Gen {
            rng,
            returns,
            outs,
            helpers,
            results: Vec::new(),
            text: None,
            checks: false,
            declared: false,
            assigned: [false; OUTS],
            reads: false,
            readable: vec![A, B],
            mutable: Vec::new(),
            loops: 0,
            counters: Vec::new(),
            lists: Vec::new(),
            vars,
        }
    }

    /// A call to one of the helpers `fits` accepts, if any may be called here: a helper that
    /// can fail needs a body that can, and not after `result n`.
    fn call(&mut self, fits: impl Fn(&Helper) -> bool) -> Option<Call2> {
        let may_fail = self.returns != Returns::Plain && !self.declared;
        let all = self.helpers.iter().enumerate();
        let callable: Vec<usize> = all
            .filter(|(_, h)| fits(h) && (may_fail || !h.fallible))
            .map(|(k, _)| k)
            .collect();
        if callable.is_empty() {
            return None;
        }
        Some(Call2 {
            helper: *self.rng.pick(&callable),
            a: self.expr(1),
            b: self.expr(1),
            arrays: match self.rng.below(3) {
                0 => [XS, YS],
                1 => [YS, XS],
                _ => [self.array(), self.array()],
            },
        })
    }

    /// An array that can be read here: half of the time a list, if there is one.
    fn array(&mut self) -> usize {
        if !self.lists.is_empty() && self.chance(2) {
            self.rng.pick(&self.lists).0
        } else {
            XS + self.rng.below(2)
        }
    }

    /// A list, made or replaced, written into or made longer. Its length stays small, because the
    /// model and the module both make it for real; it is below zero now and then.
    fn list(&mut self) -> Stmt {
        let mutable: Vec<usize> = self.lists.iter().filter(|l| l.1).map(|l| l.0).collect();
        if !mutable.is_empty() && !self.chance(3) {
            let v = *self.rng.pick(&mutable);
            if self.chance(3) {
                return Stmt::Relist(v, self.made());
            }
            if self.chance(2) {
                return Stmt::Push(v, self.expr(2));
            }
            self.reads = self.chance(3);
            let index = self.index(1);
            return Stmt::Write(v, index, self.expr(2));
        }
        let made = self.made();
        let (v, mutable) = (self.new_var(), !self.chance(4));
        self.lists.push((v, mutable));
        Stmt::List(v, mutable, made)
    }

    fn made(&mut self) -> Made {
        if self.chance(2) {
            if let Some(call) = self.call(|h| matches!(h.gives, Gives::List { .. })) {
                return Made::Call(call);
            }
        }
        if self.chance(2) {
            return if self.chance(3) {
                self.order()
            } else if self.chance(2) {
                self.part()
            } else {
                Made::Copy(self.array())
            };
        }
        let value = self.expr(2);
        Made::Fill(value, self.short())
    }

    /// A part of an array: in range always, or mostly, or as it falls. Two literals never run
    /// backwards, which would not compile.
    fn part(&mut self) -> Made {
        let array = self.array();
        let len = Box::new(Num::Len(array));
        let (from, to) = match self.rng.below(4) {
            0 => {
                let most = Num::Bound(false, Box::new(self.expr(2)), len);
                let to = Num::Bound(true, Box::new(Num::Lit(0)), Box::new(most));
                (Num::Lit(0), to)
            }
            1 => (Num::Lit(1), *len),
            2 => (self.index(2), *len),
            _ => {
                let (from, more) = (self.rng.below(3), self.rng.below(3));
                (Num::Lit(from as i32), Num::Lit((from + more) as i32))
            }
        };
        Made::Part(array, from, to)
    }

    /// The positions of one array or more, which have one length mostly when they are one array.
    fn order(&mut self) -> Made {
        let mut keys = vec![self.array()];
        while keys.len() < 3 && self.chance(3) {
            keys.push(self.array());
        }
        Made::Order(self.chance(2), keys)
    }

    /// The length of a list.
    fn short(&mut self) -> Num {
        match self.rng.below(8) {
            0..=3 => Num::Lit(3 + self.rng.below(4) as i32),
            4 | 5 => Num::Len(self.array()),
            6 => Num::Lit(self.rng.below(3) as i32 - 1),
            _ => {
                let any = Num::Var(*self.rng.pick(&self.readable));
                Num::Bin('%', Box::new(any), Box::new(Num::Lit(7)))
            }
        }
    }

    /// `result length`, and what follows it in an array function's body.
    fn fill_the_result(&mut self, length: Num, body: &mut Vec<Stmt>) {
        body.push(Stmt::Length(length.clone()));
        self.declared = true;
        body.extend(self.block(3));
        if self.chance(4) {
            return;
        }
        // The shape an author writes: fill the result from the front. Usually to its declared
        // length, so that most of these end in an answer and not in `-2`; now and then one past
        // it, which is the bounds check's edge.
        let limit = match self.rng.below(8) {
            0 => self.length(),
            1 => Num::Bin('+', Box::new(length), Box::new(Num::Lit(1))),
            _ => length,
        };
        let counter = self.new_var();
        self.counters.push(counter);
        self.readable.push(counter);
        let fill = Stmt::Put(Num::Var(counter), self.expr(2));
        if known(&limit).is_none_or(|end| end >= 0) && self.chance(2) {
            body.push(Stmt::For(counter, Num::Lit(0), limit, vec![fill]));
            self.leave(counter);
        } else {
            body.push(Stmt::While(counter, limit, None, vec![fill]));
        }
    }

    fn check(&mut self) -> Option<Stmt> {
        self.call(|h| h.gives == Gives::Nothing).map(Stmt::Check)
    }

    /// The statement that ends a body which returns something.
    fn leaves(&mut self, depth: u32) -> Stmt {
        if self.checks {
            return Stmt::Leave;
        }
        if depth > 1 && self.chance(5) {
            let cond = self.cond(1);
            let [body, other] = [(); 2].map(|()| {
                let mut branch = self.block(depth - 1);
                branch.push(self.leaves(depth - 1));
                branch
            });
            return Stmt::If(cond, body, other);
        }
        if self.text.is_some() {
            let count = 1 + self.rng.below(4);
            return Stmt::ReturnText((0..count).map(|_| self.piece(depth - 1)).collect());
        }
        if self.returns == Returns::List {
            if self.chance(3) {
                if let Some(call) = self.call(|h| matches!(h.gives, Gives::List { .. })) {
                    return Stmt::HandOn(call);
                }
            }
            return Stmt::ReturnArray(self.given_back(depth));
        }
        if self.results.is_empty() {
            return Stmt::Return(self.expr(depth));
        }
        let results = self.results.clone();
        if self.chance(2) {
            let same = |h: &Helper| {
                let Gives::Several(all) = &h.gives else {
                    return false;
                };
                all.iter()
                    .map(|(_, list)| *list)
                    .eq(results.iter().copied())
            };
            if let Some(call) = self.call(same) {
                return Stmt::HandOn(call);
            }
        }
        let mut each: Vec<Given> = Vec::new();
        for list in results {
            // The array that was named last, once more or read: it must still be whole.
            let named = each.iter().rev().find_map(|given| match given {
                Given::List(Made::Copy(array)) => Some(*array),
                _ => None,
            });
            let named = named.filter(|_| self.chance(2));
            each.push(match (list, named) {
                (true, Some(array)) => Given::List(Made::Copy(array)),
                (true, None) => Given::List(self.given_back(depth - 1)),
                (false, Some(array)) => Given::Number(Num::Len(array)),
                (false, None) => Given::Number(self.expr(depth - 1)),
            });
        }
        Stmt::ReturnMany(each)
    }

    /// A list in a `return`, where no call may stand beside others.
    fn given_back(&mut self, depth: u32) -> Made {
        match self.rng.below(7) {
            0 | 1 => self.part(),
            6 => self.order(),
            2 => {
                let value = self.expr(depth);
                Made::Fill(value, self.short())
            }
            // One that is copied and one that is handed over are different code.
            _ if !self.lists.is_empty() && !self.chance(4) => {
                Made::Copy(self.rng.pick(&self.lists).0)
            }
            _ => Made::Copy(self.array()),
        }
    }

    fn piece(&mut self, depth: u32) -> Piece {
        let may_fail = self.returns != Returns::Plain;
        match self.rng.below(10) {
            0..=4 => {
                if let Some(call) = self.call(|h| matches!(h.gives, Gives::Text { .. })) {
                    let s = self.string(PASSED);
                    return Piece::Call(call, s);
                }
            }
            5 | 6 => return Piece::Digits(self.expr(depth)),
            7 if may_fail => return Piece::Grouped(self.expr(depth)),
            8 if may_fail => {
                let s = self.string(PASSED);
                let from = self.rng.below(3) as i32;
                let to = if self.chance(4) {
                    self.expr(1)
                } else {
                    Num::Lit(from + self.rng.below(3) as i32)
                };
                // A literal end before a literal start is refused by design.
                let to = match known(&to) {
                    Some(end) if end < from => Num::Lit(from),
                    _ => to,
                };
                return Piece::Slice(s, Num::Lit(from), to);
            }
            _ => {}
        }
        Piece::Text(self.string(TEXTS.len()))
    }

    /// The body's own string, or one of the first `literals` of [`TEXTS`].
    fn string(&mut self, literals: usize) -> Text {
        let own = self.text.flatten().filter(|_| self.chance(2));
        match own {
            Some(s) => Text::Own(s),
            None => Text::Lit(TEXTS[self.rng.below(literals)]),
        }
    }

    fn receive(&mut self) -> Option<Stmt> {
        let call = self.call(|h| matches!(h.gives, Gives::Several(_)))?;
        let Gives::Several(results) = &self.helpers[call.helper].gives else {
            unreachable!("asked for one with several results");
        };
        let names = results
            .iter()
            .map(|(_, list)| (!self.chance(3)).then(|| (self.new_var(), *list)))
            .collect::<Vec<_>>();
        for (v, list) in names.iter().flatten() {
            if *list {
                self.lists.push((*v, false));
            } else {
                self.readable.push(*v);
            }
        }
        Some(Stmt::Receive(names, call))
    }

    fn chance(&mut self, one_in: usize) -> bool {
        self.rng.below(one_in) == 0
    }

    fn new_var(&mut self) -> usize {
        self.vars += 1;
        self.vars - 1
    }

    fn block(&mut self, depth: u32) -> Vec<Stmt> {
        let (readable, mutable) = (self.readable.len(), self.mutable.len());
        let lists = self.lists.len();
        let assigned = self.assigned;
        let count = 1 + self.rng.below(3);
        let body = (0..count).map(|_| self.stmt(depth)).collect();
        // What a block binds ends with it, and so does what it assigned: it may not have run.
        // The function's own block is the exception, because what follows it reads both.
        if depth < 3 {
            self.readable.truncate(readable);
            self.mutable.truncate(mutable);
            self.lists.truncate(lists);
            self.assigned = assigned;
        }
        body
    }

    /// Every `out` must be assigned on a path that returns (SPEC-out-params DP-O2).
    fn assign_missing_outs(&mut self, body: &mut Vec<Stmt>) {
        for k in 0..OUTS {
            if self.outs && !self.assigned[k] {
                body.push(Stmt::SetOut(k, self.expr(2)));
            }
        }
    }

    /// The operand of `result`, or a loop's limit: mostly small, sometimes anything.
    fn length(&mut self) -> Num {
        match self.rng.below(6) {
            0..=2 => Num::Len(XS + self.rng.below(2)),
            3 | 4 => Num::Lit(self.rng.below(6) as i32),
            _ => self.expr(1),
        }
    }

    fn stmt(&mut self, depth: u32) -> Stmt {
        if !self.helpers.is_empty() && self.chance(4) {
            if let Some(receive) = self.receive() {
                return receive;
            }
        }
        if !self.helpers.is_empty() && self.chance(6) {
            if let Some(check) = self.check() {
                return check;
            }
        }
        // More often where there is one to write into.
        let one_in = 4 - 2 * usize::from(self.lists.iter().any(|l| l.1));
        if self.returns != Returns::Plain && self.chance(one_in) {
            return self.list();
        }
        match self.rng.below(8) {
            0 | 1 if !self.mutable.is_empty() => {
                let var = *self.rng.pick(&self.mutable);
                Stmt::Set(var, self.expr(2))
            }
            2 | 3 if depth > 0 => {
                let cond = self.cond(2);
                let mut body = self.block(depth - 1);
                match self.rng.below(5) {
                    // An array-returning body has no `return`.
                    0 | 1 if self.returns != Returns::Array => {
                        self.assign_missing_outs(&mut body);
                        body.push(self.leaves(2));
                    }
                    2 if self.returns != Returns::Plain && !self.declared => {
                        body.push(Stmt::Fail(1 + self.rng.below(2) as i32));
                    }
                    3 if self.loops > 0 => body.push(Stmt::Break),
                    _ => {}
                }
                let mut other = Vec::new();
                if self.chance(2) {
                    other = self.block(depth - 1);
                    if self.chance(2) {
                        std::mem::swap(&mut body, &mut other);
                    }
                }
                let chosen = Stmt::If(cond, body, other);
                if self.outs {
                    // What both branches assigned is assigned from here on.
                    self.assigned = assigned_after(std::slice::from_ref(&chosen), self.assigned)
                        .expect("a branch that returns has assigned every `out`")
                        .expect("one of the two branches goes on");
                }
                chosen
            }
            5 if self.declared => {
                self.reads = self.chance(3);
                let index = self.index(1);
                Stmt::Put(index, self.expr(2))
            }
            7 if self.outs => {
                let k = self.rng.below(OUTS);
                let value = self.expr(2);
                self.assigned[k] = true;
                Stmt::SetOut(k, value)
            }
            4 if depth > 0 && self.counters.len() < 2 => {
                let mut grown = None;
                let limit = if !self.lists.is_empty() && self.chance(3) {
                    // The body may make this very list longer. A `for` has asked by then, and a
                    // `while` asks again; the 6 ends both.
                    let (list, mutable) = *self.rng.pick(&self.lists);
                    grown = mutable.then_some(list);
                    let len = Box::new(Num::Len(list));
                    Num::Bound(false, len, Box::new(Num::Lit(6)))
                } else if self.chance(2) {
                    Num::Len(XS + self.rng.below(2))
                } else {
                    Num::Lit(self.rng.below(6) as i32)
                };
                if self.chance(2) {
                    return self.range(limit, grown, depth);
                }
                let extra = if self.chance(3) {
                    Some(self.cond(1))
                } else {
                    None
                };
                let counter = self.new_var();
                self.readable.push(counter);
                self.counters.push(counter);
                self.loops += 1;
                let mut body = self.block(depth - 1);
                if let Some(list) = grown {
                    body.push(Stmt::Push(list, self.expr(2)));
                }
                self.loops -= 1;
                self.counters.pop();
                Stmt::While(counter, limit, extra, body)
            }
            _ => {
                let init = self.expr(3);
                let mutable = !self.chance(3);
                let var = self.new_var();
                self.readable.push(var);
                if mutable {
                    self.mutable.push(var);
                }
                Stmt::Let(var, mutable, init)
            }
        }
    }

    /// A `for`. Its bounds may be anything, but it must not run for long: a limit that is not
    /// a small one comes with a start close below it, so the edge of i32 is reached and the
    /// call still ends. A range the compiler can see runs backwards is refused (DP-J5), so
    /// neither end is written when both are known. `grown` is the list its limit measures, when
    /// the body is to make that one longer.
    fn range(&mut self, limit: Num, grown: Option<usize>, depth: u32) -> Stmt {
        let (from, to) = match self.rng.below(6) {
            0 => {
                let near = self.rng.below(6) as i32;
                (Num::Lit(i32::MAX - near), Num::Lit(i32::MAX))
            }
            1 => {
                let near = Num::Lit(1 + self.rng.below(6) as i32);
                let end = Num::Var(A);
                (Num::Bin('-', Box::new(end.clone()), Box::new(near)), end)
            }
            2 => {
                let end = Num::Var(B);
                let past = Num::Bin('+', Box::new(end.clone()), Box::new(Num::Lit(1)));
                (end, past)
            }
            3 => (Num::Lit(-(self.rng.below(4) as i32)), limit),
            _ => (Num::Lit(0), limit),
        };
        let counter = self.new_var();
        self.readable.push(counter);
        self.counters.push(counter);
        self.loops += 1;
        let mut body = self.block(depth - 1);
        if let Some(list) = grown {
            body.push(Stmt::Push(list, self.expr(2)));
        }
        if self.chance(6) {
            body.push(self.ends_the_pass(depth - 1));
        }
        self.loops -= 1;
        self.leave(counter);
        Stmt::For(counter, from, to, body)
    }

    /// A last statement after which no other pass begins: `break`, alone or in one branch or both
    /// of an `if`.
    fn ends_the_pass(&mut self, depth: u32) -> Stmt {
        if self.chance(2) {
            return Stmt::Break;
        }
        let cond = self.cond(1);
        let mut body = self.block(depth);
        body.push(Stmt::Break);
        let mut other = self.block(depth);
        if self.returns != Returns::Array && self.chance(2) {
            self.assign_missing_outs(&mut other);
            other.push(self.leaves(1));
        } else {
            other.push(Stmt::Break);
        }
        Stmt::If(cond, body, other)
    }

    /// The variable of a `for` ends with it. A `while` counter is an ordinary local.
    fn leave(&mut self, counter: usize) {
        self.counters.retain(|v| *v != counter);
        self.readable.retain(|v| *v != counter);
    }

    /// A whole expression. Only a fallible body may index (D17).
    fn expr(&mut self, depth: u32) -> Num {
        self.reads = self.returns != Returns::Plain && self.chance(3);
        self.num(depth)
    }

    fn num(&mut self, depth: u32) -> Num {
        if depth == 0 || self.chance(4) {
            return match self.rng.below(8) {
                0 | 1 => Num::Lit(*self.rng.pick(&LITERALS)),
                2 => Num::Len(self.array()),
                3 | 4 if self.reads => self.at(0),
                _ => Num::Var(*self.rng.pick(&self.readable)),
            };
        }
        match self.rng.below(10) {
            0 => match self.num(depth - 1) {
                // `-` in front of a literal is part of the literal here (`LITERALS` has them).
                Num::Lit(k) => Num::Lit(k),
                other => Num::Neg(Box::new(other)),
            },
            1 if self.reads => self.at(depth - 1),
            2 => {
                let op = *self.rng.pick(&COMPARISONS);
                let cond = Cond::Cmp(op, self.num(depth - 1), self.num(depth - 1));
                let [then, other] = [(); 2].map(|()| Box::new(self.num(depth - 1)));
                Num::Choose(Box::new(cond), then, other)
            }
            3 => {
                let larger = self.chance(2);
                let [l, r] = [(); 2].map(|()| Box::new(self.num(depth - 1)));
                Num::Bound(larger, l, r)
            }
            _ => {
                let op = *self.rng.pick(&['+', '-', '*', '/', '%']);
                let lhs = self.num(depth - 1);
                let rhs = match self.num(depth - 1) {
                    // A literal 0 divisor is refused by design (DP-D5).
                    Num::Lit(0) if op == '/' || op == '%' => Num::Lit(3),
                    other => other,
                };
                Num::Bin(op, Box::new(lhs), Box::new(rhs))
            }
        }
    }

    fn at(&mut self, depth: u32) -> Num {
        let array = self.array();
        Num::At(array, Box::new(self.index(depth)))
    }

    /// Mostly an index that is in range: a body that fails early compares little.
    fn index(&mut self, depth: u32) -> Num {
        match self.rng.below(12) {
            0..=6 if !self.counters.is_empty() => Num::Var(*self.rng.pick(&self.counters)),
            0..=9 => Num::Lit(self.rng.below(3) as i32),
            10 => match self.num(depth) {
                // A negative literal index is refused by design.
                Num::Lit(k) => Num::Lit(k.max(0)),
                other => other,
            },
            _ => Num::Var(*self.rng.pick(&self.readable)),
        }
    }

    fn cond(&mut self, depth: u32) -> Cond {
        if depth > 0 {
            match self.rng.below(6) {
                0 => {
                    return Cond::And(
                        Box::new(self.cond(depth - 1)),
                        Box::new(self.cond(depth - 1)),
                    )
                }
                1 => {
                    return Cond::Or(
                        Box::new(self.cond(depth - 1)),
                        Box::new(self.cond(depth - 1)),
                    )
                }
                2 => return Cond::Not(Box::new(self.cond(depth - 1))),
                _ => {}
            }
        }
        let op = *self.rng.pick(&COMPARISONS);
        Cond::Cmp(op, self.expr(1), self.expr(1))
    }
}

// ---- the one rule checked by breaking it ----

/// `f` without one of its `out` assignments, or `None` when it has none.
fn without_one_assignment(rng: &mut Rng, f: &Function) -> Option<Function> {
    fn count(body: &[Stmt]) -> usize {
        body.iter()
            .map(|s| match s {
                Stmt::SetOut(..) => 1,
                Stmt::If(_, body, other) => count(body) + count(other),
                Stmt::While(.., body) | Stmt::For(.., body) => count(body),
                _ => 0,
            })
            .sum()
    }
    fn remove(body: &mut Vec<Stmt>, nth: &mut usize) {
        body.retain_mut(|s| match s {
            Stmt::SetOut(..) => {
                let keep = *nth != 0;
                *nth = nth.wrapping_sub(1);
                keep
            }
            Stmt::If(_, body, other) => {
                remove(body, nth);
                remove(other, nth);
                true
            }
            Stmt::While(.., body) | Stmt::For(.., body) => {
                remove(body, nth);
                true
            }
            _ => true,
        });
    }
    let assignments = count(&f.body);
    if assignments == 0 {
        return None;
    }
    let mut f = f.clone();
    remove(&mut f.body, &mut rng.below(assignments));
    Some(f)
}

/// The rule (SPEC-out-params DP-O2): every path that returns has assigned every `out`. What a
/// `while` or a `for` assigned does not count after it. After an `if`, what each branch that
/// goes on assigned counts, and one that was not written assigned nothing (SPEC-else-min-max
/// §2.1). The end of a body with `result n` is a return.
fn assigns_every_out(f: &Function) -> bool {
    let end = assigned_after(&f.body, [!f.outs; OUTS]);
    // Only a body with `result n` has an end that is reached.
    end.is_some_and(|end| end.is_none_or(|assigned| assigned == [true; OUTS]))
}

/// What is assigned where `body` ends: `Some(None)` when every path leaves before that, by a
/// `break` too, and `None` when one returns too early.
fn assigned_after(body: &[Stmt], mut assigned: [bool; OUTS]) -> Option<Option<[bool; OUTS]>> {
    for s in body {
        match s {
            Stmt::SetOut(k, _) => assigned[*k] = true,
            Stmt::Return(_) | Stmt::ReturnText(_) | Stmt::ReturnArray(_) | Stmt::HandOn(_) => {
                return (assigned == [true; OUTS]).then_some(None);
            }
            Stmt::Fail(_) | Stmt::Break => return Some(None),
            Stmt::If(_, body, other) => {
                let ends = [
                    assigned_after(body, assigned)?,
                    assigned_after(other, assigned)?,
                ];
                assigned = match ends {
                    [Some(a), Some(b)] => std::array::from_fn(|k| a[k] && b[k]),
                    [Some(one), None] | [None, Some(one)] => one,
                    [None, None] => return Some(None),
                };
            }
            Stmt::While(.., body) | Stmt::For(.., body) => {
                assigned_after(body, assigned)?;
            }
            _ => {}
        }
    }
    Some(Some(assigned))
}

// ---- writing a function as source ----

/// Only the parentheses the tree needs, so the parser's precedence and associativity are part
/// of what is measured.
struct Writer<'a> {
    names: &'a [String],
    helpers: &'a [Helper],
    number: usize,
}

const UNARY: u8 = 6;

fn precedence(op: char) -> u8 {
    if matches!(op, '+' | '-') {
        4
    } else {
        5
    }
}

impl Writer<'_> {
    /// `min` is the loosest precedence allowed here without parentheses.
    fn num(&self, e: &Num, min: u8) -> String {
        let (text, own) = match e {
            Num::Lit(k) if *k < 0 => (k.to_string(), UNARY),
            Num::Lit(k) => (k.to_string(), 7),
            Num::Var(v) => (self.names[*v].clone(), 7),
            Num::Len(a) => (format!("len({})", self.names[*a]), 7),
            Num::At(a, i) => (format!("{}[{}]", self.names[*a], self.num(i, 0)), 7),
            Num::Neg(x) => (format!("-{}", self.num(x, 7)), UNARY),
            Num::Bin(op, l, r) => {
                let p = precedence(*op);
                // Left-associative: the right side needs parentheses at equal precedence.
                let text = format!("{} {op} {}", self.num(l, p), self.num(r, p + 1));
                (text, p)
            }
            Num::Bound(larger, l, r) => {
                let name = if *larger { "max" } else { "min" };
                (format!("{name}({}, {})", self.num(l, 0), self.num(r, 0)), 7)
            }
            Num::Choose(c, then, other) => {
                let last = match **other {
                    Num::Choose(..) => self.num(other, 0),
                    _ => format!("{{ {} }}", self.num(other, 0)),
                };
                let (c, then) = (self.cond(c, 0), self.num(then, 0));
                (format!("if {c} {{ {then} }} else {last}"), 7)
            }
        };
        if own < min {
            format!("({text})")
        } else {
            text
        }
    }

    fn cond(&self, c: &Cond, min: u8) -> String {
        let (text, own) = match c {
            Cond::Cmp(op, l, r) => (format!("{} {op} {}", self.num(l, 4), self.num(r, 4)), 3),
            Cond::And(l, r) => (format!("{} && {}", self.cond(l, 2), self.cond(r, 3)), 2),
            Cond::Or(l, r) => (format!("{} || {}", self.cond(l, 1), self.cond(r, 2)), 1),
            Cond::Not(x) => (format!("!{}", self.cond(x, 7)), UNARY),
        };
        if own < min {
            format!("({text})")
        } else {
            text
        }
    }

    fn call(&self, c: &Call2) -> String {
        self.call_with(c, None)
    }

    fn call_with(&self, c: &Call2, s: Option<&Text>) -> String {
        let marker = if self.helpers[c.helper].fallible {
            "try "
        } else {
            ""
        };
        let [xs, ys] = c.arrays;
        format!(
            "{marker}h{}_{}({}, {}, {}, {}{})",
            self.number,
            c.helper,
            self.num(&c.a, 0),
            self.num(&c.b, 0),
            self.names[xs],
            self.names[ys],
            s.map_or(String::new(), |s| format!(", {}", self.text(s)))
        )
    }

    fn text(&self, t: &Text) -> String {
        match t {
            Text::Lit(text) => format!("\"{text}\""),
            Text::Own(s) => self.names[*s].clone(),
        }
    }

    fn piece(&self, p: &Piece) -> String {
        match p {
            Piece::Text(t) => self.text(t),
            // `as` binds looser than `-x` and tighter than `*`.
            Piece::Digits(e) => format!("{} as string", self.num(e, UNARY)),
            Piece::Grouped(e) => format!("grouped({} as f64, 0)", self.num(e, UNARY)),
            Piece::Slice(s, from, to) => {
                let (from, to) = (self.num(from, 0), self.num(to, 0));
                format!("byte_slice({}, {from}, {to})", self.text(s))
            }
            Piece::Call(call, s) => self.call_with(call, Some(s)),
        }
    }

    fn made(&self, m: &Made) -> String {
        match m {
            Made::Fill(value, length) => {
                format!("[{}; {}]", self.num(value, 0), self.num(length, 0))
            }
            Made::Copy(array) => self.names[*array].clone(),
            Made::Part(array, from, to) => {
                let (from, to) = (self.num(from, 0), self.num(to, 0));
                format!("{}[{from}..{to}]", self.names[*array])
            }
            Made::Order(down, keys) => {
                let way = if *down { "desc" } else { "asc" };
                let keys: Vec<&str> = keys.iter().map(|k| self.names[*k].as_str()).collect();
                format!("positions_{way}({})", keys.join(", "))
            }
            Made::Call(call) => self.call(call),
        }
    }

    fn block(&self, body: &[Stmt], indent: usize, out: &mut String) {
        let pad = "  ".repeat(indent);
        for s in body {
            match s {
                Stmt::Let(v, mutable, e) => {
                    let kw = if *mutable { "let mut" } else { "let" };
                    let _ = writeln!(out, "{pad}{kw} {} = {}", self.names[*v], self.num(e, 0));
                }
                Stmt::Set(v, e) => {
                    let _ = writeln!(out, "{pad}{} = {}", self.names[*v], self.num(e, 0));
                }
                Stmt::If(c, body, other) => {
                    let _ = writeln!(out, "{pad}if {} {{", self.cond(c, 0));
                    self.block(body, indent + 1, out);
                    let mut other = other;
                    while let [Stmt::If(c, body, rest)] = other.as_slice() {
                        let _ = writeln!(out, "{pad}}} else if {} {{", self.cond(c, 0));
                        self.block(body, indent + 1, out);
                        other = rest;
                    }
                    if !other.is_empty() {
                        let _ = writeln!(out, "{pad}}} else {{");
                        self.block(other, indent + 1, out);
                    }
                    let _ = writeln!(out, "{pad}}}");
                }
                Stmt::While(v, limit, extra, body) => {
                    let c = &self.names[*v];
                    let _ = writeln!(out, "{pad}let mut {c} = 0");
                    let _ = write!(out, "{pad}while {c} < {}", self.num(limit, 4));
                    if let Some(extra) = extra {
                        let _ = write!(out, " && {}", self.cond(extra, 3));
                    }
                    let _ = writeln!(out, " {{");
                    self.block(body, indent + 1, out);
                    let _ = writeln!(out, "{pad}  {c} = {c} + 1\n{pad}}}");
                }
                Stmt::For(v, from, to, body) => {
                    let (from, to) = (self.num(from, 0), self.num(to, 0));
                    let _ = writeln!(out, "{pad}for {} in {from}..{to} {{", self.names[*v]);
                    self.block(body, indent + 1, out);
                    let _ = writeln!(out, "{pad}}}");
                }
                Stmt::Return(e) => {
                    let _ = writeln!(out, "{pad}return {}", self.num(e, 0));
                }
                Stmt::Fail(code) => {
                    let _ = writeln!(out, "{pad}fail E_{code}");
                }
                Stmt::SetOut(k, e) => {
                    let _ = writeln!(out, "{pad}{} = {}", self.names[OUT + k], self.num(e, 0));
                }
                Stmt::Length(e) => {
                    let _ = writeln!(out, "{pad}result {}", self.num(e, 0));
                }
                Stmt::Put(i, e) => {
                    let (i, e) = (self.num(i, 0), self.num(e, 0));
                    let _ = writeln!(out, "{pad}result[{i}] = {e}");
                }
                Stmt::Receive(names, call) => {
                    let each: Vec<&str> = names
                        .iter()
                        .map(|v| v.map_or("_", |(v, _)| &self.names[v]))
                        .collect();
                    let _ = writeln!(out, "{pad}let ({}) = {}", each.join(", "), self.call(call));
                }
                Stmt::ReturnMany(values) => {
                    let each = values.iter().map(|given| match given {
                        Given::Number(e) => self.num(e, 0),
                        Given::List(made) => self.made(made),
                    });
                    let each: Vec<String> = each.collect();
                    let _ = writeln!(out, "{pad}return ({})", each.join(", "));
                }
                Stmt::HandOn(call) => {
                    let _ = writeln!(out, "{pad}return {}", self.call(call));
                }
                Stmt::ReturnArray(made) => {
                    let _ = writeln!(out, "{pad}return {}", self.made(made));
                }
                Stmt::ReturnText(pieces) => {
                    let each: Vec<String> = pieces.iter().map(|p| self.piece(p)).collect();
                    let _ = writeln!(out, "{pad}return {}", each.join(" + "));
                }
                Stmt::Check(call) => {
                    let _ = writeln!(out, "{pad}{}", self.call(call));
                }
                Stmt::Break => {
                    let _ = writeln!(out, "{pad}break");
                }
                Stmt::Leave => {
                    let _ = writeln!(out, "{pad}return");
                }
                Stmt::List(v, mutable, made) => {
                    let kw = if *mutable { "let mut" } else { "let" };
                    let _ = writeln!(out, "{pad}{kw} {} = {}", self.names[*v], self.made(made));
                }
                Stmt::Relist(v, made) => {
                    let _ = writeln!(out, "{pad}{} = {}", self.names[*v], self.made(made));
                }
                Stmt::Write(v, i, e) => {
                    let (i, e) = (self.num(i, 0), self.num(e, 0));
                    let _ = writeln!(out, "{pad}{}[{i}] = {e}", self.names[*v]);
                }
                Stmt::Push(v, e) => {
                    let _ = writeln!(out, "{pad}push({}, {})", self.names[*v], self.num(e, 0));
                }
            }
        }
    }
}

const ERRORS: &str = "error E_1 = 1\nerror E_2 = 2\n";

fn source(f: &Function, number: usize, names: &[String]) -> String {
    let mut out = String::new();
    let writer = Writer {
        names,
        helpers: &f.helpers,
        number,
    };
    for (k, h) in f.helpers.iter().enumerate() {
        let export = |exported: bool| if exported { "export " } else { "" };
        let (export, s, gives) = match &h.gives {
            Gives::Several(results) => {
                let each: Vec<String> = results
                    .iter()
                    .map(|(r, list)| {
                        let ty = if *list { "[i32]" } else { "i32" };
                        format!("{}: {ty}", names[*r])
                    })
                    .collect();
                ("", String::new(), format!(" -> ({})", each.join(", ")))
            }
            Gives::Text { s, exported } => (
                export(*exported),
                format!(", {}: string", names[*s]),
                " -> string".to_string(),
            ),
            Gives::List { exported } => (export(*exported), String::new(), " -> [i32]".to_string()),
            Gives::Nothing => ("", String::new(), String::new()),
        };
        let _ = writeln!(
            out,
            "{export}fn h{number}_{k}({}: i32, {}: i32, {}: [i32], {}: [i32]{s}){gives}{} {{",
            names[A],
            names[B],
            names[XS],
            names[YS],
            if h.fallible { "!" } else { "" }
        );
        writer.block(&h.body, 1, &mut out);
        out.push_str("}\n");
    }
    let outs = if f.outs {
        format!(", out {}: i32, out {}: i32", names[OUT], names[OUT + 1])
    } else {
        String::new()
    };
    let returns = match f.returns {
        Returns::Plain => "i32",
        Returns::Fallible => "i32!",
        Returns::Array | Returns::List => "[i32]!",
        Returns::Text => "string!",
    };
    let _ = writeln!(
        out,
        "export fn f{number}({}: i32, {}: i32, {}: [i32], {}: [i32]{outs}) -> {returns} {{",
        names[A], names[B], names[XS], names[YS]
    );
    writer.block(&f.body, 1, &mut out);
    out.push_str("}\n");
    out
}

fn plain_names(f: &Function) -> Vec<String> {
    let mut names: Vec<String> = ["a", "b", "xs", "ys", "o", "p"].map(String::from).to_vec();
    names.extend((FIRST_LOCAL..f.vars).map(|v| format!("v{v}")));
    names
}

/// Names the generated Rust uses, or that Rust already gives a meaning. The length companion
/// `<array>_len` is added per function, because it depends on what the array is called.
const HOSTILE: [&str; 38] = [
    "MlList",
    "push",
    "__list",
    "give",
    "copy",
    "HeapAlloc",
    "T",
    "out_value",
    "result",
    // What the capacity check and the element write are made of.
    "ml_cap",
    "__n",
    "__cap",
    "Ok",
    "Err",
    "Some",
    "None",
    "ML_INTEGRAL",
    "Result",
    "Option",
    "core",
    "std",
    "ptr",
    "len",
    "add",
    "i32",
    "i64",
    "usize",
    "u8",
    "checked_add",
    "wrapping_add",
    "try_from",
    "ml_fn_f0",
    "__l",
    "__i",
    "self",
    "error",
    "E_1",
    "f0",
];

fn hostile_names(rng: &mut Rng, f: &Function) -> Vec<String> {
    let mut names = plain_names(f);
    let mut free: Vec<String> = HOSTILE.map(String::from).to_vec();
    // Arrays first: their companions are named after them.
    for v in [XS, YS]
        .into_iter()
        .chain([A, B])
        .chain(if f.outs { OUT } else { FIRST_LOCAL }..f.vars)
    {
        // Rare enough that a function with helpers, which has many names, can still pass
        // typecheck: one refused name refuses the whole function.
        if rng.below(8) != 0 {
            continue;
        }
        if v >= OUT && rng.below(4) == 0 {
            // A list has none, so there the name must simply work.
            let array = match f.lists.as_slice() {
                [_, ..] if rng.below(2) == 0 => *rng.pick(&f.lists),
                _ => XS + rng.below(2),
            };
            let companion = format!("{}_len", names[array]);
            if !names.contains(&companion) {
                names[v] = companion;
            }
        } else {
            names[v] = free.swap_remove(rng.below(free.len()));
            if free.is_empty() {
                break;
            }
        }
    }
    names
}

// ---- the model's answer ----

#[derive(Debug, Clone, PartialEq)]
struct Args {
    a: i32,
    b: i32,
    xs: Vec<i32>,
    ys: Vec<i32>,
    /// `ml_cap`, for an array-returning function, and a fifth of it for one that returns text
    /// ([`capacity`]). Never more than [`ROOM`], which is what the
    /// child's buffer really holds; at 0 the child passes a NULL buffer (Q12's probe).
    cap: i32,
}

/// Elements in the child's buffer. The ones past `ml_cap` are there to be left alone.
const ROOM: usize = 12;

/// What the host passes as `ml_cap`. A text is counted in bytes, and the same buffer holds four
/// to an element: 40 of its 48 at most.
fn capacity(returns: Returns, cap: i32) -> i32 {
    match returns {
        Returns::Text => cap.saturating_mul(5),
        Returns::Plain | Returns::Fallible | Returns::Array | Returns::List => cap,
    }
}

/// Everything a host can see after a call, in one row: the status, the returned value or
/// `*out_value`, the two `out` parameters, `*ml_needed`, and the whole buffer. A slot the
/// function's signature does not have is never passed, so it keeps the canary.
const STATUS: usize = 0;
const VALUE: usize = 1;
const FIRST_OUT: usize = 2;
const NEEDED: usize = FIRST_OUT + OUTS;
const BUFFER: usize = NEEDED + 1;
const SLOTS: usize = BUFFER + ROOM;

type Answer = [i32; SLOTS];

/// `None` where `HOST_ABI.md` makes no promise: the host must not read that slot.
type Expected = [Option<i32>; SLOTS];

fn matches(want: &Expected, got: &Answer) -> bool {
    want.iter()
        .zip(got)
        .all(|(want, got)| want.is_none_or(|want| want == *got))
}

struct Eval<'a> {
    fallible: bool,
    /// Exact values. i128 so the model never rounds or wraps before the module's i64 does.
    vars: Vec<i128>,
    helpers: &'a [Helper],
    /// The running body's own `xs` and `ys`, which its caller chose.
    arrays: [Vec<i32>; 2],
    /// By the number of the variable.
    lists: Vec<Vec<i32>>,
    /// The host's capacity.
    cap: i32,
    outs: [i32; OUTS],
    /// The declared length and the elements, once `result n` ran.
    needed: Option<i32>,
    elements: Vec<i32>,
    /// The running body's own string, and the text returned so far.
    own: &'static str,
    text: String,
    /// An intermediate left i32: the only reason a `-3` the model does not expect is tolerated.
    left_i32: bool,
}

/// `Err` is a status: a domain error, `-1`, `-2` or `-3`.
type Step<T> = Result<T, i32>;

/// How the statements of a block ended.
enum End {
    Ran,
    Broke,
    /// With the results: a number is the one element of its own.
    Returned(Vec<Vec<i32>>),
}

/// The answer, and whether an intermediate left i32 on the way.
fn expected(f: &Function, args: &Args) -> (Expected, bool) {
    let mut e = Eval {
        fallible: f.returns != Returns::Plain,
        vars: vec![0; f.vars],
        helpers: &f.helpers,
        arrays: [args.xs.clone(), args.ys.clone()],
        lists: vec![Vec::new(); f.vars],
        cap: args.cap,
        outs: [CANARY; OUTS],
        needed: None,
        elements: Vec::new(),
        own: "",
        text: String::new(),
        left_i32: false,
    };
    e.vars[A] = i128::from(args.a);
    e.vars[B] = i128::from(args.b);
    let mut ended = e.block(&f.body);
    if f.returns == Returns::Text && ended.is_ok() {
        // The NUL is counted, and a text that does not fit whole is a failure.
        let needed = e.text.len() as i32 + 1;
        e.needed = Some(needed);
        if capacity(f.returns, args.cap) < needed {
            ended = Err(INSUFFICIENT);
        }
    }
    if f.returns == Returns::List {
        // Complete before the host hears of it: the length, then the room, then the elements.
        if let Ok(list) = &mut ended {
            let list = list.take().expect("such a body ends with a `return`");
            e.elements = one(list);
            let needed = e.elements.len() as i32;
            e.needed = Some(needed);
            if args.cap.max(0) < needed {
                ended = Err(INSUFFICIENT);
            }
        }
    }
    let value = match ended {
        Ok(value) => {
            let array = matches!(f.returns, Returns::Array | Returns::List);
            assert_eq!(value.is_none(), array);
            assert!(e.text.is_empty() || f.returns == Returns::Text);
            value.and_then(|values| values.first().map(|number| number[0]))
        }
        Err(status) => return (failure(f, args, status, e.needed), e.left_i32),
    };
    let mut want = [Some(CANARY); SLOTS];
    want[STATUS] = Some(0);
    want[VALUE] = value.or(Some(CANARY));
    for (slot, out) in want[FIRST_OUT..].iter_mut().zip(e.outs) {
        *slot = Some(out);
    }
    want[NEEDED] = e.needed.or(Some(CANARY));
    if matches!(f.returns, Returns::Array | Returns::List) {
        // Between the declared length and `ml_cap` nothing is promised.
        want[BUFFER..BUFFER + offered(args)].fill(None);
    }
    for (slot, element) in want[BUFFER..].iter_mut().zip(e.elements) {
        *slot = Some(element);
    }
    if f.returns == Returns::Text {
        // Exactly the text and its NUL. The bytes after it stay the host's, inside `ml_cap` too.
        let mut written = e.text.into_bytes();
        written.push(0);
        for (slot, bytes) in want[BUFFER..].iter_mut().zip(written.chunks(4)) {
            let mut word = CANARY.to_ne_bytes();
            word[..bytes.len()].copy_from_slice(bytes);
            *slot = Some(i32::from_ne_bytes(word));
        }
    }
    (want, e.left_i32)
}

fn one(mut results: Vec<Vec<i32>>) -> Vec<i32> {
    assert_eq!(results.len(), 1);
    results.remove(0)
}

/// The elements the host offered. A negative capacity is 0.
fn offered(args: &Args) -> usize {
    usize::try_from(args.cap).unwrap_or(0)
}

/// What a failed call leaves behind (`HOST_ABI.md`, the out-parameter contract and Q12's table).
fn failure(f: &Function, args: &Args, status: i32, needed: Option<i32>) -> Expected {
    let mut want = [Some(CANARY); SLOTS];
    want[STATUS] = Some(status);
    if f.outs {
        // Written or not: DP-O3 promises neither.
        want[FIRST_OUT..NEEDED].fill(None);
    }
    // A text is measured, and a list is made, before anything is written: only the length is
    // ever told, and no other failure tells it.
    if matches!(f.returns, Returns::Text | Returns::List) && status == INSUFFICIENT {
        want[NEEDED] = needed;
    }
    if f.returns == Returns::Array {
        if status == INSUFFICIENT {
            want[NEEDED] = needed;
        } else if status < 0 {
            // `-2` and `-3` may come after `result n`, which clears the buffer.
            want[NEEDED] = None;
            want[BUFFER..BUFFER + offered(args)].fill(None);
        }
    }
    want
}

impl Eval<'_> {
    /// Every result of a helper. It fails, wraps and widens as its caller does: a helper
    /// without `!` is checked where its caller has one (SPEC-helper-check-propagation).
    fn call(&mut self, c: &Call2) -> Step<Vec<Vec<i32>>> {
        let (a, b) = (self.narrow(&c.a)?, self.narrow(&c.b)?);
        let vars = [self.vars[A], self.vars[B]];
        (self.vars[A], self.vars[B]) = (i128::from(a), i128::from(b));
        let passed = c.arrays.map(|array| self.array(array).to_vec());
        let arrays = std::mem::replace(&mut self.arrays, passed);
        let helpers = self.helpers;
        let helper = &helpers[c.helper];
        let list = matches!(helper.gives, Gives::List { .. });
        // The callee's `result n` is its own, and there is room for as much as it asks.
        let own = list.then(|| {
            let cap = std::mem::replace(&mut self.cap, i32::MAX);
            (cap, self.needed.take(), std::mem::take(&mut self.elements))
        });
        let mut results = self.block(&helper.body)?;
        if let Some((cap, needed, elements)) = own {
            let filled = std::mem::replace(&mut self.elements, elements);
            results = results.or(Some(vec![filled]));
            (self.cap, self.needed) = (cap, needed);
        }
        [self.vars[A], self.vars[B]] = vars;
        self.arrays = arrays;
        if helper.gives == Gives::Nothing {
            // It got through, by a `return` or by its end.
            return Ok(Vec::new());
        }
        Ok(results.expect("a helper with a result ends with a `return`"))
    }

    fn string(&self, t: &Text) -> &'static str {
        match t {
            Text::Lit(text) => text,
            Text::Own(_) => self.own,
        }
    }

    /// Append a piece. The leftmost one with no value decides the status.
    fn piece(&mut self, p: &Piece) -> Step<()> {
        match p {
            Piece::Text(t) => self.text.push_str(self.string(t)),
            Piece::Digits(e) => {
                let n = self.narrow(e)?;
                self.text.push_str(&n.to_string());
            }
            Piece::Grouped(e) => {
                let n = self.narrow(e)?;
                let digits = n.unsigned_abs().to_string();
                if n < 0 {
                    self.text.push('-');
                }
                for (at, digit) in digits.chars().enumerate() {
                    if at > 0 && (digits.len() - at) % 3 == 0 {
                        self.text.push(',');
                    }
                    self.text.push(digit);
                }
            }
            Piece::Slice(s, from, to) => {
                let s = self.string(s);
                let (from, to) = (self.narrow(from)?, self.narrow(to)?);
                let span = usize::try_from(from).ok().zip(usize::try_from(to).ok());
                let found = span.and_then(|(from, to)| s.get(from..to));
                self.text.push_str(found.ok_or(OUT_OF_RANGE)?);
            }
            Piece::Call(call, s) => {
                let passed = self.string(s);
                let own = std::mem::replace(&mut self.own, passed);
                self.call(call)?;
                self.own = own;
            }
        }
        Ok(())
    }

    /// The value once, then the length once; a length below zero is an empty list.
    fn made(&mut self, m: &Made) -> Step<Vec<i32>> {
        Ok(match m {
            Made::Fill(value, length) => {
                let value = self.narrow(value)?;
                vec![value; self.narrow(length)?.max(0) as usize]
            }
            Made::Copy(array) => self.array(*array).to_vec(),
            Made::Part(array, from, to) => {
                let (from, to) = (self.narrow(from)?, self.narrow(to)?);
                let len = self.array(*array).len() as i32;
                if from < 0 || to < from || to > len {
                    return Err(OUT_OF_RANGE);
                }
                self.array(*array)[from as usize..to as usize].to_vec()
            }
            // The library's stable sort, by the last key first: equal ones stay as they stood.
            Made::Order(down, keys) => {
                let len = self.array(keys[0]).len();
                if keys.iter().any(|k| self.array(*k).len() != len) {
                    return Err(OUT_OF_RANGE);
                }
                let mut order: Vec<i32> = (0..len as i32).collect();
                for key in keys.iter().rev() {
                    let of = |at: &i32| i64::from(self.array(*key)[*at as usize]);
                    order.sort_by_key(|at| if *down { -of(at) } else { of(at) });
                }
                order
            }
            Made::Call(call) => one(self.call(call)?),
        })
    }

    /// The body of a function: the results, once a `return` ran.
    fn block(&mut self, body: &[Stmt]) -> Step<Option<Vec<Vec<i32>>>> {
        Ok(match self.run(body)? {
            End::Ran => None,
            End::Returned(values) => Some(values),
            End::Broke => unreachable!("a `break` outside a loop was generated"),
        })
    }

    fn run(&mut self, body: &[Stmt]) -> Step<End> {
        for s in body {
            let done = match s {
                Stmt::Let(v, _, e) | Stmt::Set(v, e) => {
                    self.vars[*v] = i128::from(self.narrow(e)?);
                    None
                }
                Stmt::If(c, body, other) => {
                    let chosen = if self.cond(c)? { body } else { other };
                    match self.run(chosen)? {
                        End::Ran => None,
                        left => return Ok(left),
                    }
                }
                Stmt::Break => return Ok(End::Broke),
                Stmt::While(v, limit, extra, body) => self.repeat(*v, limit, extra, body)?,
                Stmt::For(v, from, to, body) => {
                    // Both ends once, in order, before the first pass; the step is not
                    // arithmetic the source wrote, so it cannot fail.
                    let (from, to) = (self.narrow(from)?, self.narrow(to)?);
                    let mut done = None;
                    for i in from..to {
                        self.vars[*v] = i128::from(i);
                        match self.run(body)? {
                            End::Ran => {}
                            End::Broke => break,
                            End::Returned(values) => {
                                done = Some(values);
                                break;
                            }
                        }
                    }
                    done
                }
                Stmt::Return(e) => Some(vec![vec![self.narrow(e)?]]),
                Stmt::ReturnMany(values) => {
                    // Each narrowed or made in its turn, used by the caller or not.
                    let each = values.iter().map(|given| match given {
                        Given::Number(e) => Ok(vec![self.narrow(e)?]),
                        Given::List(made) => self.made(made),
                    });
                    Some(each.collect::<Step<Vec<Vec<i32>>>>()?)
                }
                Stmt::HandOn(call) => Some(self.call(call)?),
                Stmt::ReturnArray(made) => Some(vec![self.made(made)?]),
                Stmt::ReturnText(pieces) => {
                    for p in pieces {
                        self.piece(p)?;
                    }
                    Some(Vec::new())
                }
                Stmt::Check(call) => {
                    self.call(call)?;
                    None
                }
                Stmt::Leave => Some(Vec::new()),
                Stmt::List(v, _, made) | Stmt::Relist(v, made) => {
                    self.lists[*v] = self.made(made)?;
                    None
                }
                Stmt::Write(v, index, e) => {
                    let index = self.narrow(index)?;
                    let at = usize::try_from(index).unwrap_or(usize::MAX);
                    if at >= self.lists[*v].len() {
                        return Err(OUT_OF_RANGE);
                    }
                    self.lists[*v][at] = self.narrow(e)?;
                    None
                }
                Stmt::Push(v, e) => {
                    let value = self.narrow(e)?;
                    self.lists[*v].push(value);
                    None
                }
                Stmt::Receive(names, call) => {
                    let results = self.call(call)?;
                    assert_eq!(names.len(), results.len());
                    for (name, value) in names.iter().zip(results) {
                        match name {
                            Some((v, true)) => self.lists[*v] = value,
                            Some((v, false)) => self.vars[*v] = i128::from(value[0]),
                            None => {}
                        }
                    }
                    None
                }
                Stmt::Fail(code) => return Err(*code),
                Stmt::SetOut(k, e) => {
                    self.outs[*k] = self.narrow(e)?;
                    None
                }
                Stmt::Length(e) => {
                    // A negative length is an empty result, and a negative capacity is 0.
                    let n = self.narrow(e)?.max(0);
                    self.needed = Some(n);
                    if n > self.cap.max(0) {
                        return Err(INSUFFICIENT);
                    }
                    self.elements = vec![0; n as usize];
                    None
                }
                Stmt::Put(index, e) => {
                    let index = self.narrow(index)?;
                    let at = usize::try_from(index).unwrap_or(usize::MAX);
                    if at >= self.elements.len() {
                        return Err(OUT_OF_RANGE);
                    }
                    self.elements[at] = self.narrow(e)?;
                    None
                }
            };
            if let Some(values) = done {
                return Ok(End::Returned(values));
            }
        }
        Ok(End::Ran)
    }

    fn repeat(
        &mut self,
        counter: usize,
        limit: &Num,
        extra: &Option<Cond>,
        body: &[Stmt],
    ) -> Step<Option<Vec<Vec<i32>>>> {
        self.vars[counter] = 0;
        loop {
            if self.vars[counter] >= self.num(limit)? {
                return Ok(None);
            }
            if let Some(extra) = extra {
                if !self.cond(extra)? {
                    return Ok(None);
                }
            }
            match self.run(body)? {
                End::Ran => {}
                // The step and the condition belong to the loop that is over.
                End::Broke => return Ok(None),
                End::Returned(values) => return Ok(Some(values)),
            }
            self.vars[counter] += 1;
        }
    }

    /// A place that needs an i32: `let`, assignment, index, length, element, `return`.
    fn narrow(&mut self, e: &Num) -> Step<i32> {
        let exact = self.num(e)?;
        i32::try_from(exact).map_err(|_| OVERFLOW)
    }

    fn num(&mut self, e: &Num) -> Step<i128> {
        let exact = match e {
            Num::Lit(k) => Some(i128::from(*k)),
            Num::Var(v) => Some(self.vars[*v]),
            Num::Len(array) => Some(self.array(*array).len() as i128),
            Num::At(array, index) => {
                let index = self.narrow(index)?;
                let found = usize::try_from(index)
                    .ok()
                    .and_then(|i| self.array(*array).get(i).copied());
                Some(i128::from(found.ok_or(OUT_OF_RANGE)?))
            }
            Num::Neg(x) => self.num(x)?.checked_neg(),
            // Both are computed, left to right, and neither is narrowed first.
            Num::Bound(larger, l, r) => {
                let (l, r) = (self.num(l)?, self.num(r)?);
                Some(if *larger { l.max(r) } else { l.min(r) })
            }
            // The other branch is not computed: it can neither fail nor leave i32.
            Num::Choose(c, then, other) => {
                let chosen = if self.cond(c)? { then } else { other };
                Some(self.num(chosen)?)
            }
            Num::Bin(op, l, r) => {
                let (l, r) = (self.num(l)?, self.num(r)?);
                match op {
                    '+' => l.checked_add(r),
                    '-' => l.checked_sub(r),
                    '*' => l.checked_mul(r),
                    // Total: a zero divisor gives 0 (SPEC-i32-division).
                    _ if r == 0 => Some(0),
                    '/' => l.checked_div(r),
                    '%' => l.checked_rem(r),
                    other => unreachable!("operator {other}"),
                }
            }
        };
        // Past i128 is past i64 too, where the module answers -3 at this operator.
        let exact = exact.ok_or(OVERFLOW)?;
        if self.fallible {
            self.left_i32 |= i32::try_from(exact).is_err();
            Ok(exact)
        } else {
            // Every operator wraps. The operands were wrapped, so the truncation is exact.
            Ok(i128::from(exact as i32))
        }
    }

    fn array(&self, array: usize) -> &[i32] {
        match array {
            XS | YS => &self.arrays[array - XS],
            list => &self.lists[list],
        }
    }

    fn cond(&mut self, c: &Cond) -> Step<bool> {
        Ok(match c {
            Cond::Cmp(op, l, r) => {
                let (l, r) = (self.num(l)?, self.num(r)?);
                match *op {
                    "<" => l < r,
                    ">" => l > r,
                    "<=" => l <= r,
                    ">=" => l >= r,
                    "==" => l == r,
                    "!=" => l != r,
                    other => unreachable!("comparison {other}"),
                }
            }
            Cond::And(l, r) => self.cond(l)? && self.cond(r)?,
            Cond::Or(l, r) => self.cond(l)? || self.cond(r)?,
            Cond::Not(x) => !self.cond(x)?,
        })
    }
}

fn random_args(rng: &mut Rng) -> Args {
    fn value(rng: &mut Rng) -> i32 {
        const EDGES: [i32; 6] = [i32::MAX, i32::MIN, -1, 46341, 65536, 1_000_000];
        if rng.below(4) == 0 {
            *rng.pick(&EDGES)
        } else {
            rng.below(12) as i32 - 3
        }
    }
    fn array(rng: &mut Rng) -> Vec<i32> {
        let length = if rng.below(4) == 0 {
            rng.below(3)
        } else {
            3 + rng.below(4)
        };
        (0..length).map(|_| value(rng)).collect()
    }
    Args {
        a: value(rng),
        b: value(rng),
        xs: array(rng),
        ys: array(rng),
        cap: match rng.below(4) {
            0 => *rng.pick(&[0, 0, -1, i32::MIN]),
            1 => rng.below(9) as i32,
            _ => 8,
        },
    }
}

// ---- calling the module in a child process ----

/// One call. `null_xs` is set only in the test that needs a call to crash.
struct Call {
    symbol: String,
    returns: Returns,
    outs: bool,
    args: Args,
    null_xs: bool,
}

/// How the child's run ended.
#[derive(Debug, PartialEq)]
struct Run {
    answers: Vec<Answer>,
    /// The call that started and never finished, if the child died or ran out of time.
    unfinished: Option<usize>,
}

const CHILD_ENV: &str = "ML_INPUT_EXPLORATION_CHILD";

/// Call everything in `plan` from a child process.
///
/// What this test looks for includes reads outside an array, and an access violation in this
/// process would take the report with it. The child writes a call's number BEFORE making it
/// and the answer after, straight to a file, so the last line names the call that never came
/// back (§2.6).
fn call_in_child(dir: &Path, dll: &Path, plan: &[Call], deadline: Duration) -> Run {
    fn list(v: &[i32]) -> String {
        v.iter().map(i32::to_string).collect::<Vec<_>>().join(",")
    }
    let mut text = String::new();
    for c in plan {
        let xs = if c.null_xs {
            "null".to_string()
        } else {
            list(&c.args.xs)
        };
        let _ = writeln!(
            text,
            "{};{:?}{};{};{};{xs};{};{}",
            c.symbol,
            c.returns,
            if c.outs { "+outs" } else { "" },
            c.args.a,
            c.args.b,
            list(&c.args.ys),
            capacity(c.returns, c.args.cap)
        );
    }
    std::fs::write(dir.join("plan"), text).expect("write the plan");
    std::fs::copy(dll, dir.join("module.dll")).expect("copy the module");
    let answers = dir.join("answers");
    std::fs::write(&answers, "").expect("clear the answers");

    let mut cmd = std::process::Command::new(std::env::current_exe().expect("current_exe"));
    cmd.args(["the_child_makes_the_calls", "--exact", "--ignored"])
        .env(CHILD_ENV, dir);
    // The deadline reports by panicking. The answers file already says which call hung, which
    // is the report wanted here, so that panic becomes "not finished".
    let ran = std::panic::catch_unwind(|| {
        common::output_with_deadline(cmd, deadline, "the generated calls")
    });

    let text = std::fs::read_to_string(&answers).expect("read the answers");
    let mut run = Run {
        answers: Vec::new(),
        unfinished: None,
    };
    for line in text.lines() {
        let fields: Vec<i32> = line
            .split_whitespace()
            .map(|f| f.parse().expect("a number"))
            .collect();
        match fields[..] {
            [number] => run.unfinished = Some(number as usize),
            [_, ref answer @ ..] => run.answers.push(answer.try_into().expect("a whole answer")),
            [] => panic!("the child wrote an empty line"),
        }
    }
    if run.unfinished.is_none() {
        // Every call answered is not enough: a module that damaged this process's memory can
        // bring it down after the last answer. And too few answers with none unfinished means
        // it stopped between calls, or never started.
        let clean = matches!(&ran, Ok(output) if output.status.success());
        assert!(
            clean && run.answers.len() == plan.len(),
            "the child answered {} of {} calls and did not end cleanly outside a call: {:?}",
            run.answers.len(),
            plan.len(),
            ran.map(|o| (o.status, String::from_utf8_lossy(&o.stdout).into_owned()))
        );
    }
    run
}

/// Not a test: the body of the child process that [`call_in_child`] starts.
#[test]
#[ignore = "started by call_in_child, which sets the plan"]
fn the_child_makes_the_calls() {
    let Some(dir) = std::env::var_os(CHILD_ENV).map(PathBuf::from) else {
        return;
    };
    fn list(text: &str) -> Vec<i32> {
        text.split(',')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse().expect("a number"))
            .collect()
    }
    let module = Module::load(dir.join("module.dll").to_str().expect("utf-8")).expect("load");
    let mut answers = std::fs::File::options()
        .append(true)
        .open(dir.join("answers"))
        .expect("open the answers");
    let plan = std::fs::read_to_string(dir.join("plan")).expect("read the plan");
    for (number, line) in plan.lines().enumerate() {
        let f: Vec<&str> = line.split(';').collect();
        let (a, b): (i32, i32) = (f[2].parse().expect("a"), f[3].parse().expect("b"));
        let (xs, ys) = (list(if f[4] == "null" { "" } else { f[4] }), list(f[5]));
        let (xs_ptr, xs_len) = if f[4] == "null" {
            (std::ptr::null(), 1)
        } else {
            (xs.as_ptr(), xs.len() as i32)
        };
        let (ys_ptr, ys_len) = (ys.as_ptr(), ys.len() as i32);
        let symbol = module
            .symbol(format!("mlx_{}\0", f[0]).as_bytes())
            .expect("symbol");

        let cap: i32 = f[6].parse().expect("cap");
        let mut row: Answer = [CANARY; SLOTS];
        let (head, buffer) = row.split_at_mut(BUFFER);
        let buffer = if cap == 0 {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr()
        };
        let [status, value, o, p, needed] = head else {
            unreachable!("the slots before the buffer");
        };

        // The signature every generated function starts with, and what this one adds to it.
        macro_rules! call {
            ($($more:expr => $ty:ty),*) => {{
                type Signature =
                    extern "C" fn(i32, i32, *const i32, i32, *const i32, i32 $(, $ty)*) -> i32;
                let call: Signature = unsafe { std::mem::transmute(symbol) };
                call(a, b, xs_ptr, xs_len, ys_ptr, ys_len $(, $more)*)
            }};
        }
        type Out = *mut i32;

        write!(answers, "{number}").expect("write");
        // The declared outs come first and what the return type adds comes last (DP-O1).
        match f[1] {
            "Plain" => (*status, *value) = (0, call!()),
            "Plain+outs" => (*status, *value) = (0, call!(o => Out, p => Out)),
            "Fallible" => *status = call!(value => Out),
            "Fallible+outs" => *status = call!(o => Out, p => Out, value => Out),
            "Array" | "List" | "Text" => *status = call!(buffer => Out, cap => i32, needed => Out),
            "Array+outs" | "List+outs" | "Text+outs" => {
                *status = call!(o => Out, p => Out, buffer => Out, cap => i32, needed => Out)
            }
            other => panic!("the plan says {other:?}"),
        }
        let answer: Vec<String> = row.iter().map(i32::to_string).collect();
        // One write: the file is unbuffered, so that a crash loses nothing.
        answers
            .write_all(format!(" {}\n", answer.join(" ")).as_bytes())
            .expect("write");
    }
}

// ---- building ----

/// Build every source into one module: 400 functions in one cargo build cost seconds, 400
/// builds would cost an hour.
///
/// The caller has already compiled each source on its own, so a failure here is the generated
/// Rust. The culprit reported is the shortest: the sources go in by length, and the shortest
/// prefix that fails ends with it.
fn build(sources: &[(usize, String)], dir: &Path, seed: u64) -> PathBuf {
    let mut by_length: Vec<&(usize, String)> = sources.iter().collect();
    by_length.sort_by_key(|(number, src)| (src.len(), *number));
    let try_first = |n: usize| {
        let mut src = ERRORS.to_string();
        src.extend(by_length[..n].iter().map(|(_, s)| s.as_str()));
        emit_artifacts(&src, "explore", dir)
    };
    let error = match try_first(by_length.len()) {
        Ok(artifacts) => return artifacts.dll,
        Err(e) => e,
    };
    let (mut builds, mut fails) = (0, by_length.len());
    let mut error = error.to_string();
    while fails - builds > 1 {
        let middle = builds + (fails - builds) / 2;
        match try_first(middle) {
            Ok(_) => builds = middle,
            Err(e) => (fails, error) = (middle, e.to_string()),
        }
    }
    let (number, src) = by_length[fails - 1];
    panic!(
        "typecheck accepted this source and the generated Rust did not build. Seed {seed:#x}, \
         function {number}:\n{ERRORS}{src}\n{error}"
    );
}

// ---- comparing ----

#[derive(Debug, Default)]
struct Tally {
    calls: usize,
    values: usize,
    /// Successful calls that returned at least one element.
    arrays: usize,
    /// The same, by `return xs`.
    lists: usize,
    /// Successful calls that returned a text that is not empty.
    texts: usize,
    domain_errors: usize,
    truncated: usize,
    out_of_range: usize,
    overflows: usize,
    /// The model left i32 on the way and still reached an answer other than `-3` …
    may_overflow: usize,
    /// … and the module answered `-3` (DP-X4).
    tolerated: usize,
}

/// Call every function in `sources` and compare each answer with the model's.
fn compare(
    functions: &[Function],
    sources: &[(usize, String)],
    calls: &[Vec<Args>],
    dir: &Path,
    seed: u64,
) -> Tally {
    let dll = build(sources, dir, seed);
    let mut plan = Vec::new();
    let mut origin = Vec::new();
    for (at, (number, _)) in sources.iter().enumerate() {
        for args in &calls[*number] {
            origin.push(at);
            plan.push(Call {
                symbol: format!("f{number}"),
                returns: functions[*number].returns,
                outs: functions[*number].outs,
                args: args.clone(),
                null_xs: false,
            });
        }
    }
    let run = call_in_child(dir, &dll, &plan, Duration::from_secs(60));

    let mut tally = Tally::default();
    // (source, call, expected, got)
    let mut wrong: Vec<(usize, usize, Expected, String)> = Vec::new();
    for (n, got) in run.answers.iter().enumerate() {
        let f = &functions[sources[origin[n]].0];
        let (want, left_i32) = expected(f, &plan[n].args);
        tally.calls += 1;
        match got[STATUS] {
            0 if f.returns == Returns::Array => tally.arrays += usize::from(got[NEEDED] > 0),
            0 if f.returns == Returns::List => tally.lists += usize::from(got[NEEDED] > 0),
            0 if f.returns == Returns::Text => tally.texts += usize::from(got[NEEDED] > 1),
            0 => tally.values += 1,
            INSUFFICIENT => tally.truncated += 1,
            OUT_OF_RANGE => tally.out_of_range += 1,
            OVERFLOW => tally.overflows += 1,
            _ => tally.domain_errors += 1,
        }
        let may_overflow = left_i32 && want[STATUS] != Some(OVERFLOW);
        tally.may_overflow += usize::from(may_overflow);
        if may_overflow && matches(&failure(f, &plan[n].args, OVERFLOW, None), got) {
            tally.tolerated += 1;
        } else if !matches(&want, got) {
            wrong.push((origin[n], n, want, format!("{got:?}")));
        }
    }
    if let Some(n) = run.unfinished {
        let (want, _) = expected(&functions[sources[origin[n]].0], &plan[n].args);
        wrong.push((
            origin[n],
            n,
            want,
            "nothing: the call never came back".into(),
        ));
    }

    let shortest = wrong.iter().min_by_key(|(at, ..)| sources[*at].1.len());
    if let Some((at, n, want, got)) = shortest {
        let (number, src) = &sources[*at];
        // A call that never came back is the last one made, so this can be a few of 16,000.
        let made = run.answers.len() + usize::from(run.unfinished.is_some());
        panic!(
            "{} of the {made} calls made (of {}) differ from the model. The shortest source, \
             seed {seed:#x}, function {number}:\n{ERRORS}{src}\ncalled with {:?}\n[status, \
             value, out, out, needed, the buffer] with None where nothing is promised and \
             {CANARY} where nothing may be written\nexpected {want:?}\ngot      {got}",
            wrong.len(),
            plan.len(),
            plan[*n].args
        );
    }
    tally
}

/// The wide-intermediate cap (§2.3): exact where the module can be, `-3` for at most half.
fn within_the_cap(tally: &Tally) -> bool {
    tally.tolerated * 2 <= tally.may_overflow
}

fn functions(seed: u64) -> (Vec<Function>, Vec<Vec<Args>>, Rng) {
    let mut rng = Rng::new(seed);
    let functions: Vec<Function> = (0..FUNCTIONS).map(|_| generate(&mut rng)).collect();
    let calls = (0..FUNCTIONS)
        .map(|_| (0..CALLS).map(|_| random_args(&mut rng)).collect())
        .collect();
    (functions, calls, rng)
}

/// SPEC-generated-outputs acceptances A, B and C for one seed.
fn explore(seed: u64) {
    let (functions, calls, mut rng) = functions(seed);
    let dir = common::TempOut::new(&format!("explore_{seed:x}"));

    // Plain names: the model says every one of these is legal, so a refusal is a failure.
    let plain: Vec<(usize, String)> = functions
        .iter()
        .enumerate()
        .map(|(n, f)| (n, source(f, n, &plain_names(f))))
        .collect();
    let refused = plain
        .iter()
        .filter_map(|(n, src)| Some((n, src, compile(src).err()?)))
        .min_by_key(|(_, src, _)| src.len());
    if let Some((n, src, e)) = refused {
        panic!(
            "the compiler refused a source the model calls legal. Decide which is wrong first. \
             Seed {seed:#x}, function {n}: {e}\n{ERRORS}{src}"
        );
    }
    // What a caller does with several results, by the shape of the line that does it.
    let lines = |shape: fn(&str) -> bool| -> usize {
        let all = plain.iter().flat_map(|(_, src)| src.lines());
        all.filter(|l| shape(l.trim_start())).count()
    };
    let shapes = [
        lines(|l| l.starts_with("let (") && !l.contains("= try ")),
        lines(|l| l.starts_with("let (") && l.contains("= try ")),
        lines(|l| l.starts_with("let (") && (l.contains("_,") || l.contains("_)"))),
        lines(|l| l.starts_with("return h")),
        lines(|l| l.starts_with("return try h")),
    ];
    println!("  seed {seed:#x}, received, with `try`, with `_`, handed on, with `try`: {shapes:?}");
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with a text function, by where the call stands and what is called.
    fn text_calls(l: &str) -> bool {
        l.starts_with("return ") && l.contains("\")")
    }
    let shapes = [
        lines(|l| l.starts_with("export fn h") && l.ends_with("-> string! {")),
        lines(|l| l.starts_with("fn h") && l.ends_with("-> string {")),
        lines(|l| l.starts_with("fn h") && l.ends_with("-> string! {")),
        lines(|l| text_calls(l) && l.starts_with("return h")),
        lines(|l| text_calls(l) && l.contains(" + h")),
        lines(|l| text_calls(l) && l.contains(" + try h")),
    ];
    println!(
        "  seed {seed:#x}, text: exported, without `!`, with `!`, called first, called later, \
         with `try`: {shapes:?}"
    );
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with a helper that has no result.
    let shapes = [
        lines(|l| l.starts_with("fn h") && l.ends_with(")! {") && !l.contains("->")),
        lines(|l| l.starts_with("try h")),
        lines(|l| l == "return"),
    ];
    println!("  seed {seed:#x}, without a result: declared, called, left early: {shapes:?}");
    // The last line of such a helper, when it is neither `return` nor `fail`.
    let falls_off = functions.iter().flat_map(|f| &f.helpers).any(|h| {
        h.gives == Gives::Nothing && !matches!(h.body.last(), Some(Stmt::Leave | Stmt::Fail(_)))
    });
    assert!(
        shapes.iter().all(|n| *n > 0) && falls_off,
        "a shape is missing: {shapes:?}, a body that just ends: {falls_off}"
    );
    // And with a list. Every plain name of a local starts with `v`.
    let shapes = [
        lines(|l| l.starts_with("let mut v") && l.contains("= [")),
        lines(|l| l.starts_with("let v") && l.contains("= [")),
        lines(|l| l.starts_with("let ") && (l.ends_with("= xs") || l.ends_with("= ys"))),
        lines(|l| l.starts_with('v') && l.contains(" = [")),
        lines(|l| l.starts_with('v') && (l.ends_with("= xs") || l.ends_with("= ys"))),
        lines(|l| l.starts_with('v') && l.contains("] = ")),
        lines(|l| l.contains("len(v")),
        lines(|l| l.starts_with("let (") && !l.contains("s, ")),
        lines(|l| l.starts_with("push(v")),
        lines(|l| l.starts_with("push(v") && l.contains(", len(v")),
        grown_while_counted(&functions, false),
        grown_while_counted(&functions, true),
        lines(|l| l.starts_with("let") && l.contains("..")),
        lines(|l| l.starts_with('v') && l.contains("..")),
        lines(|l| l.starts_with("return") && l.contains("..")),
    ];
    println!(
        "  seed {seed:#x}, lists: made, made for good, copied, replaced, by a copy, written \
         into, measured, passed, made longer, by a length, by the `while` it bounds, by the \
         `for`, a part declared, assigned, returned: {shapes:?}"
    );
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with positions in order.
    fn orders(l: &str) -> bool {
        l.contains("positions_")
    }
    let shapes = [
        lines(|l| orders(l) && l.starts_with("let")),
        lines(|l| orders(l) && l.starts_with('v')),
        lines(|l| orders(l) && l.starts_with("return positions_")),
        lines(|l| orders(l) && l.starts_with("return (")),
        lines(|l| l.contains("positions_desc(")),
        lines(|l| l.contains("positions_asc(")),
        lines(|l| {
            let (_, keys) = l.split_once("positions_").unwrap_or_default();
            keys.split_once(')')
                .is_some_and(|(keys, _)| keys.contains(", "))
        }),
    ];
    println!(
        "  seed {seed:#x}, positions: declared, assigned, returned, among results, the largest \
         first, the smallest first, by several lists: {shapes:?}"
    );
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with one that a function returns.
    let shapes = [
        lines(|l| l.starts_with("fn h") && l.ends_with("-> [i32]! {")),
        lines(|l| l.starts_with("export fn h") && l.ends_with("-> [i32]! {")),
        lines(|l| l.starts_with("let v") && l.contains(" = try h")),
        lines(|l| l.starts_with("let mut v") && l.contains(" = try h")),
        lines(|l| l.starts_with('v') && l.contains(" = try h")),
        lines(|l| l == "return xs" || l == "return ys"),
    ];
    println!(
        "  seed {seed:#x}, returned lists: inside, exported, received, to change, assigned, a \
         parameter: {shapes:?}"
    );
    // The two ways are told apart in the model: an array body without a `return` fills.
    let (mut fills, mut returns, mut handed_on) = (0, 0, 0);
    let helpers = functions.iter().flat_map(|f| &f.helpers);
    for h in helpers.filter(|h| matches!(h.gives, Gives::List { .. })) {
        match h.body.last() {
            Some(Stmt::HandOn(_)) => handed_on += 1,
            Some(Stmt::ReturnArray(_)) => returns += 1,
            _ if h.body.iter().any(|s| matches!(s, Stmt::Length(_))) => fills += 1,
            _ => {}
        }
    }
    assert!(
        shapes.iter().all(|n| *n > 0) && fills * returns * handed_on > 0,
        "a shape is missing: {shapes:?}, {fills} {returns} {handed_on}"
    );
    // And with a list among several results, by what stands in its place.
    let shapes = given_back_among_others(&functions);
    println!(
        "  seed {seed:#x}, lists among results: received, dropped, handed on, its own list, one \
         twice, one read after it was named, a parameter, a new one, a part, a new one alone: \
         {shapes:?}"
    );
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with an `else`, of a statement and of a value.
    let ends = |f: &&Function| matches!(f.body.last(), Some(Stmt::If(..)));
    let shapes = [
        lines(|l| l == "} else {"),
        lines(|l| l.starts_with("} else if ")),
        lines(|l| l.contains(" } else { ")),
        lines(|l| l.contains(" } else if ")),
        lines(|l| l.contains("* if ") || l.contains("+ if ") || l.contains("- if ")),
        functions.iter().filter(ends).count(),
    ];
    println!(
        "  seed {seed:#x}, `else`, `else if`, in a value, in arithmetic, at the end of a body: \
         {shapes:?}"
    );
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with `min` and `max`: at all, around arithmetic, inside it, and over an array read.
    let shapes = [
        lines(|l| l.contains("min(")),
        lines(|l| l.contains("max(")),
        lines(|l| l.contains("min(v") || l.contains("max(v")),
        lines(|l| l.contains("* m") || l.contains("+ m") || l.contains("- m")),
        lines(|l| l.contains("min(xs[") || l.contains("max(xs[")),
    ];
    println!("  seed {seed:#x}, `min`, `max`, over a name, in arithmetic, over a read: {shapes:?}");
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    // And with a `break`, by the loop it ends and by what stands around it.
    let mut shapes = [0; 4];
    for f in &functions {
        for body in f.helpers.iter().map(|h| &h.body).chain([&f.body]) {
            count_breaks(body, None, &mut shapes);
        }
    }
    println!("  seed {seed:#x}, `break` in `while`, in `for`, alone, in both branches: {shapes:?}");
    assert!(
        shapes.iter().all(|n| *n > 0),
        "a shape is missing: {shapes:?}"
    );
    let tally = compare(&functions, &plain, &calls, &dir, seed);
    println!("  seed {seed:#x}, plain names: {tally:?}");
    assert!(
        tally.values > 0
            && tally.arrays > 0
            && tally.lists > 0
            && tally.texts > 0
            && tally.domain_errors > 0
            && tally.truncated > 0
            && tally.out_of_range > 0
            && tally.overflows > 0,
        "not every kind of answer was reached, so the comparison is narrower than it claims: \
         {tally:?}"
    );
    assert!(
        within_the_cap(&tally),
        "more than half of the calls with an exact answer were refused with -3: {tally:?}"
    );

    // One `out` assignment removed: the compiler refuses it exactly when the rule does.
    let (mut refused, mut accepted) = (0, 0);
    for (n, f) in functions.iter().enumerate() {
        assert!(assigns_every_out(f), "the generator broke the rule in {n}");
        let Some(f) = without_one_assignment(&mut rng, f) else {
            continue;
        };
        let src = source(&f, n, &plain_names(&f));
        let compiled = compile(&src);
        assert_eq!(
            compiled.is_ok(),
            assigns_every_out(&f),
            "the compiler and the model disagree on whether every `out` is assigned. Seed \
             {seed:#x}, function {n}: {:?}\n{ERRORS}{src}",
            compiled.err().map(|e| e.to_string())
        );
        *(if compiled.is_ok() {
            &mut accepted
        } else {
            &mut refused
        }) += 1;
    }
    println!("  seed {seed:#x}, one assignment removed: {refused} refused, {accepted} accepted");
    assert!(
        refused > 0 && accepted > 0,
        "only one side of the rule was reached"
    );

    // Hostile names: refused by typecheck, or the same answers.
    let hostile: Vec<(usize, String)> = functions
        .iter()
        .enumerate()
        .map(|(n, f)| (n, source(f, n, &hostile_names(&mut rng, f))))
        .filter(|(n, src)| *src != plain[*n].1 && compile(src).is_ok())
        .collect();
    assert!(
        hostile.len() >= 50,
        "typecheck accepted only {} renamed functions",
        hostile.len()
    );
    let tally = compare(&functions, &hostile, &calls, &dir, seed);
    println!(
        "  seed {seed:#x}, hostile names: {} functions, {tally:?}",
        hostile.len()
    );
}

/// The loops whose end is the length of a list that their own body makes longer.
fn grown_while_counted(functions: &[Function], by_for: bool) -> usize {
    fn pushes(body: &[Stmt], list: usize) -> bool {
        body.iter().any(|s| match s {
            Stmt::Push(v, _) => *v == list,
            Stmt::If(_, body, other) => pushes(body, list) || pushes(other, list),
            Stmt::While(.., body) | Stmt::For(.., body) => pushes(body, list),
            _ => false,
        })
    }
    fn count(body: &[Stmt], by_for: bool) -> usize {
        let one = |s: &Stmt| match s {
            Stmt::If(_, body, other) => count(body, by_for) + count(other, by_for),
            Stmt::While(_, limit, _, inner) | Stmt::For(_, _, limit, inner) => {
                let of_this_kind = matches!(s, Stmt::For(..)) == by_for;
                let grown = matches!(limit, Num::Bound(_, len, _)
                    if matches!(**len, Num::Len(v) if pushes(inner, v)));
                usize::from(of_this_kind && grown) + count(inner, by_for)
            }
            _ => 0,
        };
        body.iter().map(one).sum()
    }
    let bodies = |f: &Function| -> usize {
        let helpers = f.helpers.iter().map(|h| &h.body);
        helpers.chain([&f.body]).map(|b| count(b, by_for)).sum()
    };
    functions.iter().map(bodies).sum()
}

/// In the order `explore` prints them.
fn given_back_among_others(functions: &[Function]) -> [usize; 10] {
    fn count(body: &[Stmt], helpers: &[Helper], found: &mut [usize; 10]) {
        let own = |given: &Given| match given {
            Given::List(Made::Copy(v)) if *v != XS && *v != YS => Some(*v),
            _ => None,
        };
        for s in body {
            match s {
                Stmt::If(_, body, other) => {
                    count(body, helpers, found);
                    count(other, helpers, found);
                }
                Stmt::While(.., body) | Stmt::For(.., body) => count(body, helpers, found),
                Stmt::Receive(names, call) => {
                    let Gives::Several(results) = &helpers[call.helper].gives else {
                        unreachable!("only several results are received");
                    };
                    for (name, (_, list)) in names.iter().zip(results) {
                        found[usize::from(name.is_none())] += usize::from(*list);
                    }
                }
                Stmt::HandOn(call) => {
                    if let Gives::Several(results) = &helpers[call.helper].gives {
                        found[2] += usize::from(results.iter().any(|(_, list)| *list));
                    }
                }
                Stmt::ReturnMany(values) => {
                    for (at, given) in values.iter().enumerate() {
                        let after = &values[at + 1..];
                        if let Some(v) = own(given) {
                            found[3] += 1;
                            found[4] += usize::from(after.iter().any(|g| own(g) == Some(v)));
                            let read = Given::Number(Num::Len(v));
                            found[5] += usize::from(after.contains(&read));
                        }
                        match given {
                            Given::List(Made::Copy(XS | YS)) => found[6] += 1,
                            Given::List(Made::Fill(..)) => found[7] += 1,
                            Given::List(Made::Part(..)) => found[8] += 1,
                            _ => {}
                        }
                    }
                }
                Stmt::ReturnArray(Made::Fill(..)) => found[9] += 1,
                _ => {}
            }
        }
    }
    let mut found = [0; 10];
    for f in functions {
        for body in f.helpers.iter().map(|h| &h.body).chain([&f.body]) {
            count(body, &f.helpers, &mut found);
        }
    }
    found
}

/// `around` is the innermost loop, `true` for a `for`.
fn count_breaks(body: &[Stmt], around: Option<bool>, found: &mut [usize; 4]) {
    let breaks = |body: &[Stmt]| body.last() == Some(&Stmt::Break);
    for s in body {
        match s {
            Stmt::Break => found[usize::from(around.expect("a loop around it"))] += 1,
            Stmt::If(_, body, other) => {
                found[3] += usize::from(breaks(body) && breaks(other));
                count_breaks(body, around, found);
                count_breaks(other, around, found);
            }
            Stmt::While(.., body) => count_breaks(body, Some(false), found),
            Stmt::For(.., body) => {
                found[2] += usize::from(breaks(body));
                count_breaks(body, Some(true), found);
            }
            _ => {}
        }
    }
}

fn compile(function: &str) -> Result<String, mlc::CompileError> {
    mlc::compile_to_rust(&format!("{ERRORS}{function}"))
}

// ---- tests ----

#[test]
fn generated_functions_match_the_model_for_the_fixed_seed() {
    explore(FIXED_SEED);
}

/// New inputs whenever `compiler/src` changes, and only then (DP-X5). If this is red on a pull
/// request that did not cause it, the defect was already there: fix it first.
#[test]
fn generated_functions_match_the_model_for_the_compiler_source_seed() {
    explore(common::compiler_source_seed());
}

/// Acceptance E: a seed names its inputs, so a report can be reproduced from it.
#[test]
fn a_seed_always_generates_the_same_sources_and_arguments() {
    let written = |seed| {
        let (functions, calls, mut rng) = functions(seed);
        let sources: Vec<String> = functions
            .iter()
            .enumerate()
            .map(|(n, f)| source(f, n, &hostile_names(&mut rng, f)))
            .collect();
        (sources, calls)
    };
    assert_eq!(written(7), written(7));
    assert_ne!(written(7).0, written(8).0);
}

/// Acceptance E: a call that never comes back is the call that gets reported, whether the child
/// died in it or was killed at the deadline.
#[test]
fn a_call_that_never_comes_back_is_the_one_reported() {
    let src = "export fn first(a: i32, b: i32, xs: [i32], ys: [i32]) -> i32! { return xs[0] }\n\
               export fn spin(a: i32, b: i32, xs: [i32], ys: [i32]) -> i32 {\n\
               let mut n = a\n while a == b { n = n + 1 }\n return n }";
    let dir = common::TempOut::new("explore_child");
    let dll = emit_artifacts(src, "child", &dir).expect("build").dll;
    let call = |symbol: &str, a: i32, null_xs: bool| Call {
        symbol: symbol.to_string(),
        returns: if symbol == "first" {
            Returns::Fallible
        } else {
            Returns::Plain
        },
        outs: false,
        args: Args {
            a,
            b: 0,
            xs: vec![41],
            ys: vec![],
            cap: 0,
        },
        null_xs,
    };
    let fine = || call("first", 1, false);

    let run = call_in_child(&dir, &dll, &[fine(), fine()], Duration::from_secs(60));
    let mut answer: Answer = [CANARY; SLOTS];
    (answer[STATUS], answer[VALUE]) = (0, 41);
    assert_eq!(run.answers, [answer, answer]);
    assert_eq!(run.unfinished, None);

    // A null array of length 1: `xs[0]` passes the bounds check and reads address 0.
    let died = [fine(), call("first", 1, true), fine()];
    let run = call_in_child(&dir, &dll, &died, Duration::from_secs(60));
    assert_eq!((run.answers.len(), run.unfinished), (1, Some(1)));

    // `a == b` never changes, so this loop does not end.
    let hung = [fine(), fine(), call("spin", 0, false)];
    let run = call_in_child(&dir, &dll, &hung, Duration::from_secs(3));
    assert_eq!((run.answers.len(), run.unfinished), (2, Some(2)));
}
