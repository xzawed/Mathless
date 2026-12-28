//! Recursive-descent parser for the Mathless MVP subset (W2).
//!
//! Grammar (informal). This block is the contract a reader checks the parser against, so it
//! has to be the grammar the file parses — it had drifted on five productions: `type` still
//! listed only `f64|bool` (i32 and string have both landed since), `module` did not mention
//! `error`, `function` did not mention the `!` that makes it fallible, `stmt` did not mention
//! any of the three `try` forms, and `primary` did not mention string literals.
//!
//! ```text
//! module    := (function | error_decl | const_decl)*
//! error_decl:= 'error' ident '=' int_literal            … 1..=i32::MAX (Q13)
//! const_decl:= 'export'? 'const' ident '=' '-'? (int_literal | number)
//!            | 'export'? 'const' ident '=' ('true' | 'false')
//!                                                      … `const` is contextual (SPEC-constants)
//! function  := 'export'? 'fn' ident '(' params? ')' '->' (type | results) '!'? block
//!                                                      … '!' = fallible (D17)
//!            | 'fn' ident '(' params? ')' '!' block    … no result (SPEC-check-functions)
//! results   := '(' result (',' result)+ ')'            … two or more (SPEC-several-results)
//! result    := ident ':' type
//! params    := param (',' param)*
//! param     := 'out'? ident ':' type
//! type      := 'f64' | 'bool' | 'i32' | 'string'
//! block     := '{' stmt* '}'
//! stmt      := if_stmt | 'while' expr block
//!            | 'for' ident 'in' expr '..' expr block    … `for` and `in` are contextual
//!            | 'return' expr?
//!            | 'return' '(' expr (',' expr)+ ')'       … the comma is what tells it from an expr
//!            | 'fail' ident
//!            | try_call                                … a callee without a result
//!            | 'let' 'mut'? ident '=' expr
//!            | 'let' '(' ident (',' ident)+ ')' '=' (call | try_call)    … '_' is an ident
//!            | ident '=' expr
//! if_stmt   := 'if' expr block ('else' (if_stmt | block))?
//! if_value  := 'if' expr '{' expr '}' 'else' (if_value | '{' expr '}')
//!                                                      … after `if` a statement is what is read
//!                                                      … first, so this one never starts one
//! try_call  := 'try' ident '(' args? ')'               … `typeck` allows it as the whole
//!                                                      … `expr` of a statement above, and as a
//!                                                      … piece of a returned text
//! expr      := or
//! or        := and ('||' and)*
//! and       := compare ('&&' compare)*
//! compare   := add (('<'|'>'|'<='|'>='|'=='|'!=') add)*
//! add       := mul (('+'|'-') mul)*
//! mul       := cast (('*'|'/'|'%') cast)*
//! cast      := unary ('as' type)*
//! unary     := ('-'|'!') unary | primary
//! primary   := number | int_literal | string_literal | 'true' | 'false'
//!            | ident | ident '(' args? ')' | try_call | '(' expr ')' | if_value
//! args      := expr (',' expr)*
//! ```
//!
//! Not in the grammar and enforced elsewhere, because they are not shape questions: the
//! nesting limit ([`MAX_NESTING`]), and every rule about which of these forms is legal WHERE
//! (`typeck`) — an `out` parameter is export-only, a `string` return demands `!`, a `try`
//! caller must itself be fallible.

// Exempt from the crate-wide `wildcard_enum_match_arm` deny (compiler/Cargo.toml).
//
// The wildcards here match a `Token`, and they do two things: choose the noun in an
// "expected …, found …" message, and end a precedence loop (`_ => break`). Neither writes an
// artifact — a new token falling through gives a less helpful sentence, or stops a loop that
// would have stopped anyway on a token no production accepts. The deny is aimed at the sites
// between the IR and an emitted `.dll`/`.h`/`.pas`/`.lib`, which is where the measured
// failure was silent (see the note in compiler/Cargo.toml).
//
// (An earlier draft of this note said "every wildcard chooses a diagnostic", which is not
// true of `_ => break`. Grok caught it while verifying the change that added the note —
// which is the defect class this whole change is about, committed in the comment explaining
// the fix for it.)
//
// Exempting a whole module is coarser than exempting each site; that is deliberate, and its
// limit is that a future artifact-deciding match added HERE would not be asked. There is
// none today: this module produces the AST and never writes a file.
#![allow(clippy::wildcard_enum_match_arm)]

use crate::ast::*;
use crate::error::ParseError;
use crate::lexer::{Spanned, Token};
use crate::typeck::RESULT;

/// What someone who wrote the elements out, or gave a list a type, is told.
const A_NEW_LIST: &str = "a list is made with `[value; length]`, as in `let mut xs = [0; n]` — \
     every element starts as the value, and is then written one at a time with `xs[i] = …`. An \
     empty one is `[0; 0]`, and `push(xs, value)` adds an element to its end. A function that \
     returns an array (`-> [i32]!`) ends with `return xs`, or declares the length with `result n` \
     and then writes `result[i] = …`";

pub fn parse(tokens: Vec<Spanned>) -> Result<Module, ParseError> {
    Parser::new(tokens).parse_module()
}

/// The depth of the deepest path through a function body, counted **iteratively**.
///
/// Iterative because a recursive depth check is exactly the thing being guarded against: it
/// would overflow on the input it exists to refuse, which is a guard that dies rather than
/// fires. The worklist holds `(node, depth_so_far)` pairs and never recurses.
///
/// A block's statements are siblings, so a body of a thousand statements is depth 1; nesting
/// is what counts. Parentheses contribute nothing — `(((x)))` parses to `x` — which is one
/// half of why [`MAX_NESTING`] alone was the wrong measure.
fn tree_depth(body: &[Stmt]) -> u32 {
    // `Stmt` and `Expr` are walked by one loop over an enum of the two, so a new statement
    // form has to say how deep it goes rather than being silently treated as a leaf.
    enum Node<'a> {
        S(&'a Stmt),
        E(&'a Expr),
    }
    let mut max = 0u32;
    let mut work: Vec<(Node<'_>, u32)> = body.iter().map(|s| (Node::S(s), 1)).collect();
    while let Some((n, d)) = work.pop() {
        max = max.max(d);
        match n {
            Node::S(s) => match s {
                Stmt::If { cond, body, other } => {
                    work.push((Node::E(cond), d + 1));
                    let both = body.iter().chain(other);
                    work.extend(both.map(|s| (Node::S(s), d + 1)));
                }
                Stmt::While { cond, body } => {
                    work.push((Node::E(cond), d + 1));
                    work.extend(body.iter().map(|s| (Node::S(s), d + 1)));
                }
                Stmt::For { from, to, body, .. } => {
                    work.push((Node::E(from), d + 1));
                    work.push((Node::E(to), d + 1));
                    work.extend(body.iter().map(|s| (Node::S(s), d + 1)));
                }
                Stmt::Return(e)
                | Stmt::Let { value: e, .. }
                | Stmt::Assign { value: e, .. }
                | Stmt::ResultLen(e) => work.push((Node::E(e), d + 1)),
                // Both subtrees count: `result[f(g(x))] = h(y)` nests on either side, and a
                // depth walker that looked at only one of them would under-report exactly the
                // input designed to blow the stack.
                Stmt::ResultSet { index, value } | Stmt::SetElem { index, value, .. } => {
                    work.push((Node::E(index), d + 1));
                    work.push((Node::E(value), d + 1));
                }
                Stmt::TryCall { args, .. }
                | Stmt::Call { args, .. }
                | Stmt::LetMany { args, .. }
                | Stmt::ReturnMany(args) => work.extend(args.iter().map(|a| (Node::E(a), d + 1))),
                Stmt::Fail(_) | Stmt::ReturnNothing | Stmt::Break => {}
            },
            Node::E(e) => match e {
                Expr::Unary { operand, .. } | Expr::Cast { operand, .. } => {
                    work.push((Node::E(operand), d + 1))
                }
                Expr::Binary { lhs, rhs, .. } => {
                    work.push((Node::E(lhs), d + 1));
                    work.push((Node::E(rhs), d + 1));
                }
                Expr::Call { args, .. } | Expr::TryCall { args, .. } => {
                    work.extend(args.iter().map(|a| (Node::E(a), d + 1)))
                }
                Expr::If { cond, then, other } => {
                    work.extend([cond, then, other].map(|e| (Node::E(e), d + 1)));
                }
                // The base is a name, so only the index is a subtree.
                Expr::Index { index, .. } => work.push((Node::E(index), d + 1)),
                Expr::NewList { value, length } => {
                    work.push((Node::E(value), d + 1));
                    work.push((Node::E(length), d + 1));
                }
                Expr::Part { from, to, .. } => {
                    work.push((Node::E(from), d + 1));
                    work.push((Node::E(to), d + 1));
                }
                Expr::Number(_) | Expr::Str(_) | Expr::Int(_) | Expr::Bool(_) | Expr::Var(_) => {}
            },
        }
    }
    max
}

/// How many frames of recursive descent the PARSER may spend.
///
/// Measured on the CLI before this limit existed (debug build): `return` with 110 nested
/// parentheses compiled all the way to a `.dll`, 125 aborted the process with
/// `thread 'main' has overflowed its stack` and exit 127 — no diagnostic, no position.
/// 100 nested `if` blocks compiled; 150 aborted the same way.
///
/// **This counts frames, not tree depth, and the two are different quantities.** The doc that
/// stood here claimed it covered every pass — "a tree the parser accepts has to be safe for
/// all of them" — and that was false, measured: `return x + x + … + x` with 160 terms spends
/// ONE `enter()` (the precedence levels loop rather than recurse) and builds a left spine 159
/// nodes deep, so it sailed past this limit and killed `typeck` with the exact pre-limit
/// signature, exit 127 and no message.
///
/// It also over-counted in the other direction: `(((x)))` costs three frames here and builds
/// **no** nodes at all, because a parenthesised expression is just the expression.
///
/// So there are two resources and they get two limits. This one protects the parser's own
/// stack; [`MAX_TREE_DEPTH`] protects every pass that walks the tree the parser returns.
const MAX_NESTING: u32 = 64;

/// How deep the TREE may be — the quantity `typeck`, `codegen` and `Drop` each recurse over.
///
/// Measured on the CLI, bisected with `return x + x + … + x` whose AST is a left spine one
/// node shorter than the term count:
///
/// | terms | AST depth | `mlc build` |
/// |---|---|---|
/// | 140 | 139 | exit 0 |
/// | 160 | 159 | **exit 127**, no diagnostic |
///
/// Isolated per pass: the parser survives 500 terms, dropping the tree survives 500, and
/// `compile_to_ir` dies at 200. The killer is the typechecker, and codegen walks the same
/// shape right behind it.
///
/// **The cliff moves as the passes grow, and it has passed this limit once**: on the main
/// thread's 1 MiB a debug build came to die at 48 to 58 levels. The CLI therefore brings its own
/// stack (`STACK` in `main.rs`), and `the_cli_builds_the_deepest_program_it_accepts` builds one
/// program of each shape at this depth. A caller of the library needs a thread that can do the
/// same: 2 MiB, Rust's default for a new thread, is enough for the tests.
///
/// 64 is far above anything hand-written — the deepest expression in `examples/` is 4. It is
/// checked ITERATIVELY (see `tree_depth`), because a recursive depth check would be the very
/// thing it is guarding against.
const MAX_TREE_DEPTH: u32 = 64;

/// What both limits say about a chain, which looks flat to its author. Parentheses are the
/// advice that always works: `let` cannot name a part of a text, which is built only where it
/// is returned.
const CHAIN_LEVELS: &str = "and so does every operator in a chain like `a + b + c`. Split a long \
     chain in two with parentheses: `(…) + (…)`, and a long `else if` into separate `if`s that \
     each end in `return`";

/// What follows a branch of an `if`.
enum AfterBranch {
    Nothing,
    Else,
    /// `else` is consumed and the parser stands on the `if`.
    ElseIf,
}

struct Parser {
    toks: Vec<Spanned>,
    pos: usize,
    /// Current recursive-descent depth — see [`MAX_NESTING`].
    depth: u32,
    /// How many loops stand around the cursor. A function holds no other function, so this is 0
    /// at the start of each.
    loops: u32,
}

impl Parser {
    fn new(toks: Vec<Spanned>) -> Self {
        Parser {
            toks,
            pos: 0,
            depth: 0,
            loops: 0,
        }
    }

    /// Descend one level, or refuse before the stack runs out.
    ///
    /// Expressions and blocks share one counter because the stack does: a `return` inside 40
    /// nested `if`s inside 30 parentheses costs 70 frames regardless of which construct spent
    /// them. Every caller pairs this with `self.depth -= 1` on the way out, including the
    /// error path, so a rejected parse does not leave the counter raised.
    /// Build a binary node, and count the level it adds to the TREE.
    ///
    /// This is the accounting point the frame counter could not be. Every precedence level
    /// below builds its chain in a **loop**, so the parser's own stack does not grow — but the
    /// tree does, one level per iteration, and that is what `typeck`, `codegen` and `Drop`
    /// recurse over. Measured before wraps were counted: `return x + x + … + x` with 160 terms
    /// spent exactly one `enter()` and killed the typechecker at exit 127 with no message; at
    /// 20 000 terms the process died **inside the parser, dropping the tree it had just
    /// refused** — the refusal could not be delivered because delivering it meant freeing what
    /// had already been built.
    ///
    /// So the level is charged when the node is created and released when the whole expression
    /// is (see [`Parser::parse_expr`]), which keeps the tree bounded during construction and
    /// not merely checked afterwards.
    ///
    /// **The two sides stand beside each other, so the deeper one counts and the other does
    /// not.** `start` is the counter before `lhs`; `rhs` is parsed from there, and the node goes
    /// on top of whichever side went further. Adding the two up charged every node of the
    /// expression: 32 pieces of `n as string` were 65 levels, and their tree has 34.
    fn wrap(
        &mut self,
        op: BinOp,
        lhs: Expr,
        start: u32,
        parse_rhs: fn(&mut Self) -> Result<Expr, ParseError>,
    ) -> Result<Expr, ParseError> {
        let after_lhs = std::mem::replace(&mut self.depth, start);
        let rhs = parse_rhs(self)?;
        self.depth = self.depth.max(after_lhs);
        self.enter()?;
        Ok(Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        })
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        if self.depth >= MAX_NESTING {
            return self.err_as_written(format!(
                "this is nested more than {MAX_NESTING} levels deep. Blocks, parentheses, calls, \
                 conversions and every `else if` each add a level, {CHAIN_LEVELS}"
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn peek(&self) -> &Token {
        // Bounds-safe: the stream always ends in `Eof` and the parser stops there, but never
        // index out of range even if that invariant is somehow violated.
        static EOF: Token = Token::Eof;
        self.toks.get(self.pos).map(|s| &s.tok).unwrap_or(&EOF)
    }

    /// Look `n` tokens past the cursor. Bounds-safe like [`Parser::peek`].
    fn peek_at(&self, n: usize) -> &Token {
        static EOF: Token = Token::Eof;
        self.toks.get(self.pos + n).map(|s| &s.tok).unwrap_or(&EOF)
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        // Only the header of a `for` and the brackets after a name accept a `..`. So wherever
        // the parser stops ON one the range is what is wrong, whichever token was expected
        // there: `let k = 0..n` would otherwise be told about a statement.
        if self.peek() == &Token::DotDot {
            return self.err_as_written(
                "a range `a..b` belongs only in the header of a loop, `for i in a..b { … }`, and \
                 in the brackets of a part of an array, `xs[a..b]` — cut a string with \
                 `byte_slice(s, from, to)`",
            );
        }
        self.err_as_written(msg)
    }

    /// [`Self::err`] for a rule about something other than the token the parser stands on: the
    /// message is the one given, even on a `..`.
    fn err_as_written<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        // Report at the current token, or the last one (the `Eof`) if `pos` is past the end;
        // `toks` is never empty (tokenize always appends `Eof`).
        let s = self.toks.get(self.pos).or_else(|| self.toks.last());
        let (line, col) = s.map(|s| (s.line, s.col)).unwrap_or((0, 0));
        Err(ParseError::new(msg, line, col))
    }

    /// Consume `want` or produce "expected {what}, found {token}".
    fn eat(&mut self, want: &Token, what: &str) -> Result<(), ParseError> {
        if self.peek() == want {
            self.pos += 1;
            Ok(())
        } else {
            // A declaration form the language does not have yet reads as an ordinary
            // identifier here, so the default message names the token and not the gap. Measured
            // on `struct P { x: i32 }`; the same applies to `const`, `import` and friends.
            //
            // Scoped to the `fn` expectation, which is the top-level item position. `eat` is
            // shared, so without this a `struct` where a `)` was expected would be
            // told "the top level takes `export fn`…" — a confident wrong answer, and this
            // change exists to stop giving those (Grok verify).
            if want == &Token::Fn {
                if let Token::Ident(name) = self.peek() {
                    if let Some(gap) = Self::unsupported_declaration(name) {
                        let msg = format!(
                            "{gap} are not in Mathless yet — the top level takes `export fn`, \
                             `fn`, `error` or `const`"
                        );
                        return self.err(msg);
                    }
                }
            }
            if self.peek() == &Token::Semicolon {
                return self.err(Self::NO_SEPARATOR);
            }
            self.err(format!("expected {what}, found {}", self.peek().shown()))
        }
    }

    const NO_SEPARATOR: &'static str = "`;` has no place here — nothing separates statements in \
         Mathless, so leave it out. It stands only in a new list, `[value; length]`";

    fn ident(&mut self, what: &str) -> Result<String, ParseError> {
        match self.peek().clone() {
            Token::Ident(s) => {
                self.pos += 1;
                Ok(s)
            }
            // Keywords are the common near-miss here (`fn f(mut: f64)`, `let let = 1`), and
            // they never reach the reserved-word check in `reserved.rs` because the lexer
            // already claimed them. Name the keyword instead of dumping the token variant.
            other => match other.keyword_text() {
                Some(kw) => self.err(format!(
                    "expected {what}, found keyword `{kw}` — keywords cannot be used as names"
                )),
                None => self.err(format!("expected {what}, found {}", other.shown())),
            },
        }
    }

    fn parse_module(&mut self) -> Result<Module, ParseError> {
        let mut functions = Vec::new();
        let mut errors = Vec::new();
        let mut consts = Vec::new();
        while *self.peek() != Token::Eof {
            if *self.peek() == Token::Error {
                errors.push(self.parse_error_decl()?);
            } else if self.at_const_decl() {
                consts.push(self.parse_const_decl()?);
            } else {
                let f = self.parse_function()?;
                // Checked here, per function, because this is the last moment the parser can
                // still say WHERE — the AST carries no spans, so a whole-module check could
                // only report a position it invented. The cursor is at the function's closing
                // brace, which is the honest answer to "which function".
                let depth = tree_depth(&f.body);
                if depth > MAX_TREE_DEPTH {
                    return self.err_as_written(format!(
                        "function '{}' is {depth} levels deep; the limit is {MAX_TREE_DEPTH}. \
                         Blocks, calls, conversions and every `else if` each add a level, \
                         {CHAIN_LEVELS}",
                        f.name
                    ));
                }
                functions.push(f);
            }
        }
        Ok(Module {
            functions,
            errors,
            consts,
        })
    }

    /// Is the cursor at `const NAME` or `export const NAME`?
    ///
    /// `const` is not a keyword: `fn const()` compiled before this slice and still does
    /// (SPEC-constants §2.1). It means a declaration only where a top-level item starts, and
    /// only when a name follows — which is never true of a function, whose next token is `fn`.
    fn at_const_decl(&self) -> bool {
        let at = |n: usize| matches!(self.peek_at(n), Token::Ident(s) if s == "const");
        let named = |n: usize| matches!(self.peek_at(n), Token::Ident(_));
        (at(0) && named(1)) || (*self.peek() == Token::Export && at(1) && named(2))
    }

    /// `const NAME = <literal>` / `export const NAME = <literal>` (SPEC-constants DP-K4).
    ///
    /// The value is ONE literal, optionally negated. Anything else — an operator after it,
    /// another constant's name, `-true` — is refused here with the rule, because the
    /// alternative is a confusing "expected 'fn'" at whatever token comes next.
    fn parse_const_decl(&mut self) -> Result<ConstDecl, ParseError> {
        let exported = if *self.peek() == Token::Export {
            self.pos += 1;
            true
        } else {
            false
        };
        self.pos += 1; // `const`, checked by `at_const_decl`
        let name = self.ident("constant name")?;
        self.refuse_annotation("const", &name)?;
        self.eat(&Token::Assign, "'='")?;
        let negated = if *self.peek() == Token::Minus {
            self.pos += 1;
            true
        } else {
            false
        };
        let value = match (self.peek().clone(), negated) {
            (Token::Int(i), _) => ConstValue::Int(if negated { -i } else { i }),
            (Token::Number(x), _) => ConstValue::Float(if negated { -x } else { x }),
            (Token::True, false) => ConstValue::Bool(true),
            (Token::False, false) => ConstValue::Bool(false),
            _ => return self.single_literal_err(&name),
        };
        self.pos += 1;
        // Only a token that CONTINUES the value is this constant's fault — `const A = 1 + 1`
        // stops here rather than one token later. Anything else is the next item's to answer
        // for: a `struct` on the following line is refused as a struct, not as this constant.
        let continues_value = matches!(
            self.peek(),
            Token::Plus
                | Token::Minus
                | Token::Star
                | Token::Slash
                | Token::Percent
                | Token::Lt
                | Token::Gt
                | Token::Le
                | Token::Ge
                | Token::EqEq
                | Token::Ne
                | Token::AndAnd
                | Token::OrOr
                | Token::As
                | Token::LParen
                | Token::LBracket
        );
        if continues_value {
            return self.single_literal_err(&name);
        }
        Ok(ConstDecl {
            name,
            value,
            exported,
        })
    }

    /// `let x: i32 = 1`. Types are written on parameters and returns only, so the `:` is
    /// answered here rather than as "expected '='".
    fn refuse_annotation(&self, keyword: &str, name: &str) -> Result<(), ParseError> {
        if self.peek() != &Token::Colon {
            return Ok(());
        }
        // `let mut out: [i32] = []`: the type is not all that has to change.
        if self.peek_at(1) == &Token::LBracket {
            return self.err(if keyword == "const" {
                format!("'{name}' would be an array, and a constant is one number or bool")
            } else {
                format!("'{name}' takes no type here — {A_NEW_LIST}")
            });
        }
        self.err(format!(
            "'{name}' takes no type here — write `{keyword} {name} = …` and the value decides: \
             `1` is an i32, `1.0` an f64"
        ))
    }

    /// A name in type position that is not a type. The list is short enough to print whole.
    fn unknown_type<T>(&self, name: &str) -> Result<T, ParseError> {
        let wide = match name {
            "i64" | "u64" | "long" => {
                ". There is no 64-bit integer: an f64 holds every whole number up to 2^53 exactly"
            }
            _ => "",
        };
        self.err(format!(
            "`{name}` is not a type in Mathless — the types are f64, bool, i32, string and the \
             arrays [f64], [bool], [i32]{wide}"
        ))
    }

    fn single_literal_err<T>(&self, name: &str) -> Result<T, ParseError> {
        self.err(format!(
            "constant '{name}' must be a single literal — an integer, a number or `true`/`false`, \
             optionally negated with `-`. Expressions and other constants' names are not \
             constant values (SPEC-constants DP-K4)"
        ))
    }

    /// The plural noun for a declaration keyword the language does not have, or `None`.
    ///
    /// Deliberately a short list of forms a user coming from C#, Pascal or Rust would
    /// actually type. It is not a reserved-word list — these stay legal as ordinary names
    /// (`fn struct(...)` is fine since #101); this only improves the message when one of them
    /// appears where a top-level item was expected.
    fn unsupported_declaration(name: &str) -> Option<&'static str> {
        match name {
            "struct" | "record" => Some("struct declarations"),
            "class" | "interface" => Some("classes"),
            "enum" => Some("enums"),
            "import" | "uses" => Some("imports"),
            "type" => Some("type aliases"),
            _ => None,
        }
    }

    /// The plural noun for a control-flow form the language does not have, or `None`.
    ///
    /// Same shape and same caveat as [`Self::unsupported_declaration`]: these stay legal as
    /// ordinary names, and this only improves the message where a statement was expected.
    fn unsupported_statement(name: &str) -> Option<&'static str> {
        match name {
            "switch" | "match" | "case" => Some("`switch`/`match` statements"),
            "do" | "repeat" => Some("`do`/`repeat` loops"),
            _ => None,
        }
    }

    /// `error NAME = N` — N must be **strictly positive**, and the code enforces `i > 0`.
    ///
    /// This said "0 is OK", which read as a rule about N and is not one. D17/Q13 splits the
    /// whole i32 status space: `0` **is** success, positive is a module-defined domain error,
    /// negative is reserved for the runtime and the ABI. So `0` is a perfectly good *status* —
    /// and for that exact reason it cannot also be a declared error. Measured: `error E = 0`
    /// is refused with "error code must be a positive integer (1..=2147483647)".
    fn parse_error_decl(&mut self) -> Result<ErrorDecl, ParseError> {
        self.eat(&Token::Error, "'error'")?;
        let name = self.ident("error code name")?;
        self.eat(&Token::Assign, "'='")?;
        match self.peek().clone() {
            Token::Int(i) if i > 0 && i <= i32::MAX as i64 => {
                self.pos += 1;
                Ok(ErrorDecl {
                    name,
                    code: i as i32,
                })
            }
            other => self.err(format!(
                "error code must be a positive integer (1..={}), found {}",
                i32::MAX,
                other.shown()
            )),
        }
    }

    fn parse_function(&mut self) -> Result<Function, ParseError> {
        // `export fn …` is visible to hosts; a bare `fn …` is internal to the module and
        // never reaches the export table (SPEC-calls section 2.3).
        let exported = if self.peek() == &Token::Export {
            self.pos += 1;
            true
        } else {
            false
        };
        self.eat(&Token::Fn, "'fn'")?;
        let name = self.ident("function name")?;
        self.eat(&Token::LParen, "'('")?;

        let mut params = Vec::new();
        if *self.peek() != Token::RParen {
            loop {
                // `out p: T` — the marker sits before the name, as in Pascal and C#. The
                // generated Delphi unit already spells `out` for D17's implicit out-param,
                // so the surface and that binding agree.
                let out = if *self.peek() == Token::Out {
                    self.pos += 1;
                    true
                } else {
                    false
                };
                let pname = self.ident("parameter name")?;
                self.eat(&Token::Colon, "':'")?;
                let ty = self.parse_type()?;
                params.push(Param {
                    name: pname,
                    ty,
                    out,
                });
                if *self.peek() == Token::Comma {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        self.eat(&Token::RParen, "')'")?;
        let (ret, results) = self.parse_declared_result(&name, exported)?;
        // `-> T!` marks the function fallible (D17 ABI = i32 status + out-param).
        let fallible = if *self.peek() == Token::Bang {
            self.pos += 1;
            true
        } else {
            false
        };
        let body = self.parse_block()?;
        Ok(Function {
            name,
            params,
            ret,
            results,
            fallible,
            exported,
            body,
        })
    }

    /// What a declaration says between its parameters and the `!`: `-> T`, `-> (a: T, b: T)`, or
    /// nothing at all in an internal function that has the mark (SPEC-check-functions §2.1).
    fn parse_declared_result(
        &mut self,
        name: &str,
        exported: bool,
    ) -> Result<(Type, Vec<NamedResult>), ParseError> {
        // What other languages write where there is no result.
        let spelled_nothing = match self.peek_at(1) {
            Token::Bang => true,
            Token::Ident(word) => matches!(word.as_str(), "void" | "unit"),
            Token::LParen => self.peek_at(2) == &Token::RParen,
            _ => false,
        };
        match self.peek() {
            Token::Bang if self.peek_at(1) == &Token::Arrow => {
                self.pos += 2;
                let (ty, results) = self.parse_type_or_results()?;
                let ty = if results.is_empty() {
                    crate::typeck::ir_type(ty).to_string()
                } else {
                    let each: Vec<String> = results
                        .iter()
                        .map(|r| format!("{}: {}", r.name, crate::typeck::ir_type(r.ty)))
                        .collect();
                    format!("({})", each.join(", "))
                };
                self.err(format!("`!` comes after the type: `-> {ty}!`"))
            }
            Token::Bang if !exported => Ok((Type::Nothing, Vec::new())),
            // Without a result in one of its other spellings, or without a word about it.
            Token::Bang | Token::LBrace if exported => self.export_without_a_result(name),
            Token::Arrow if spelled_nothing && exported => self.export_without_a_result(name),
            Token::LBrace => self.err(format!(
                "'{name}' does not say what it returns. If it only checks something, mark that \
                 it can fail: `fn {name}(…)!`. If it returns a value, write the type, as in `-> i32`"
            )),
            Token::Arrow if spelled_nothing => self.err(format!(
                "a function that returns nothing is declared without `->`, as `fn {name}(…)!`. One that \
                 returns a value writes its type, as in `-> i32`"
            )),
            _ => {
                self.eat(&Token::Arrow, "'->'")?;
                self.parse_type_or_results()
            }
        }
    }

    fn export_without_a_result<T>(&self, name: &str) -> Result<T, ParseError> {
        self.err(format!(
            "an `export fn` gives the host a value, so '{name}' needs a result type, as in \
             `-> i32`. One that only checks something is `-> bool!` and ends with `return true`"
        ))
    }

    fn parse_type_or_results(&mut self) -> Result<(Type, Vec<NamedResult>), ParseError> {
        if self.peek() == &Token::LParen {
            Ok((Type::Several, self.parse_results()?))
        } else {
            Ok((self.parse_type()?, Vec::new()))
        }
    }

    /// Step over a `,` if one is next. A list that has one goes on, so `(a, b,)` is refused.
    fn skip_comma(&mut self) -> bool {
        let next = self.peek() == &Token::Comma;
        self.pos += usize::from(next);
        next
    }

    /// `(goods: i32, ship: i32)` after `->` (SPEC-several-results §2.1).
    ///
    /// Types without names are read to the end before they are refused, so the message can show
    /// the author's own list with the names put in.
    fn parse_results(&mut self) -> Result<Vec<NamedResult>, ParseError> {
        let open = self.pos;
        self.pos += 1;
        let mut results: Vec<(Option<String>, Type)> = Vec::new();
        // `-> ()` does not get here: `parse_declared_result` answers it.
        let mut more = true;
        while more {
            let name = if self.peek_at(1) == &Token::Colon {
                let name = self.ident("the name of a result")?;
                self.pos += 1;
                Some(name)
            } else {
                None
            };
            results.push((name, self.parse_type()?));
            more = self.skip_comma();
        }
        self.eat(&Token::RParen, "')' to close the list of results")?;
        let spelled = |ty: Type| crate::typeck::ir_type(ty).to_string();
        if let [(_, ty)] = results.as_slice() {
            self.pos = open;
            let ty = spelled(*ty);
            return self.err(format!(
                "one result is written without parentheses or a name: `-> {ty}`"
            ));
        }
        if results.iter().any(|(name, _)| name.is_none()) {
            let list: Vec<String> = results
                .iter()
                .map(|(name, ty)| {
                    let name = name.as_deref().unwrap_or("name");
                    format!("{name}: {}", spelled(*ty))
                })
                .collect();
            self.pos = open;
            return self.err(format!(
                "each of several results needs a name, as a parameter does: `-> ({})`. The names \
                 say which is which, and the compiler refuses a call that receives them in \
                 another order",
                list.join(", ")
            ));
        }
        Ok(results
            .into_iter()
            .filter_map(|(name, ty)| name.map(|name| NamedResult { name, ty }))
            .collect())
    }

    /// Does the parenthesis at token `open` hold a list — a comma of its own, not one inside a
    /// call or another parenthesis? With it, where the parenthesis closes (or where the tokens
    /// that could belong to it end). A brace ends them, unless an `if` in here has opened it.
    fn list_at(&self, open: usize) -> (bool, usize) {
        let (mut depth, mut commas) = (0u32, false);
        let (mut chooses, mut braces) = (false, 0u32);
        for (i, t) in self.toks.iter().enumerate().skip(open) {
            match t.tok {
                Token::If => chooses = true,
                Token::LBrace if chooses => {
                    braces += 1;
                    depth += 1;
                }
                Token::RBrace if braces > 0 => {
                    braces -= 1;
                    depth = depth.saturating_sub(1);
                }
                Token::LParen | Token::LBracket => depth += 1,
                Token::RParen | Token::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return (commas, i);
                    }
                }
                Token::Comma if depth == 1 => commas = true,
                Token::LBrace | Token::RBrace | Token::Eof => return (commas, i),
                _ => {}
            }
        }
        (commas, self.toks.len())
    }

    /// Said for `(a, b)` wherever a value belongs.
    const NOT_A_VALUE: &'static str = "`(a, b)` is not a value in Mathless — several values \
         stand together only after `return`, as in `return (a, b)`, and in the `let` that \
         receives them, `let (a, b) = f(…)`";

    /// Said for `(a, b) = f(…)`, in both places the parser can meet it.
    const RECEIVE_THEN_ASSIGN: &'static str = "several results are received by a `let` — write \
         `let (x, y) = f(…)`, then assign them one at a time: `a = x`";

    /// `(a, _, …) = [try] f(…)`, after `let`.
    fn parse_let_many(&mut self) -> Result<Stmt, ParseError> {
        self.pos += 1; // '('
        let mut names = Vec::new();
        let mut more = self.peek() != &Token::RParen;
        while more {
            if self.peek() == &Token::Mut {
                return self.err(Self::RECEIVED_IS_IMMUTABLE);
            }
            let name = self.ident("a name for a result, or `_`")?;
            if self.peek() == &Token::Colon {
                return self.err(format!(
                    "'{name}' takes no type here — the declaration of the called function has it"
                ));
            }
            names.push((name != "_").then_some(name));
            more = self.skip_comma();
        }
        self.eat(&Token::RParen, "')' to close the list of names")?;
        match names.as_slice() {
            [] => return self.err("a name for each result goes here: `let (a, b) = f(…)`"),
            [one] => {
                let one = one.as_deref().unwrap_or("a");
                return self.err(format!(
                    "one value is received without parentheses: `let {one} = …`"
                ));
            }
            _ => {}
        }
        self.eat(&Token::Assign, "'='")?;
        if self.peek() == &Token::Try {
            let (callee, args) = self.parse_try_call()?;
            return Ok(Stmt::LetMany {
                names,
                tried: true,
                callee,
                args,
            });
        }
        let at = self.pos;
        // `(n, n)` on the right is the same mistake as `n` there, so it gets the same answer.
        let value = if self.peek() == &Token::LParen {
            None
        } else {
            Some(self.parse_expr()?)
        };
        match value {
            Some(Expr::Call { name, args }) => Ok(Stmt::LetMany {
                names,
                tried: false,
                callee: name,
                args,
            }),
            _ => {
                self.pos = at;
                self.err(
                    "`let (a, b) = f(…)` receives the results of one call, and there is nothing \
                     else it can take apart. Give each value its own `let`",
                )
            }
        }
    }

    const RECEIVED_IS_IMMUTABLE: &'static str = "results are received without `mut` — write \
         `let (a, b) = f(…)`, and for one that has to change, `let mut x = a` after it";

    fn parse_type(&mut self) -> Result<Type, ParseError> {
        let ty = self.parse_type_inner()?;
        // `f64[]` — the other spelling, and the one a C-family user reaches for first. It
        // parses as a scalar and then stops on the bracket, so without this the message is
        // "expected ')'": true, and about the wrong thing. Measured 2026-09-05 as one of the
        // three gaps that reported a character instead of a feature.
        if self.peek() == &Token::LBracket {
            return self.err(
                "an array type is written `[T]`, not `T[]` — write `[f64]`, `[bool]` or \
                 `[i32]` (SPEC-array-input DP-A1)"
                    .to_string(),
            );
        }
        Ok(ty)
    }

    fn parse_type_inner(&mut self) -> Result<Type, ParseError> {
        match self.peek().clone() {
            Token::Ident(s) if s == "f64" => {
                self.pos += 1;
                Ok(Type::F64)
            }
            Token::Ident(s) if s == "bool" => {
                self.pos += 1;
                Ok(Type::Bool)
            }
            Token::Ident(s) if s == "i32" => {
                self.pos += 1;
                Ok(Type::I32)
            }
            // `string` is a type NAME, not a keyword, so it stays usable as an identifier —
            // the same choice DP-R1 made for the rounding builtins.
            Token::Ident(s) if s == "string" => {
                self.pos += 1;
                Ok(Type::Str)
            }
            // `[T]` (DP-A1). The elements are checked HERE rather than after the fact, so the
            // message can name the element that is wrong instead of the bracket.
            Token::LBracket => {
                self.pos += 1;
                let elem = match self.peek().clone() {
                    Token::Ident(s) if s == "f64" => ArrayElem::F64,
                    Token::Ident(s) if s == "bool" => ArrayElem::Bool,
                    Token::Ident(s) if s == "i32" => ArrayElem::I32,
                    Token::Ident(s) if s == "string" => {
                        return self.err(
                            "an array of `string` is not in Mathless — array elements are \
                             scalars (f64|bool|i32). A string is itself variable length \
                             (SPEC-array-input 2.1)"
                                .to_string(),
                        );
                    }
                    Token::LBracket => {
                        return self.err(
                            "a nested array (`[[T]]`) is not in Mathless — array elements are \
                             scalars (f64|bool|i32)"
                                .to_string(),
                        );
                    }
                    Token::Ident(s) => return self.unknown_type(&s),
                    other => {
                        return self.err(format!(
                            "expected an array element type (f64|bool|i32), found {}",
                            other.shown()
                        ));
                    }
                };
                self.pos += 1;
                self.eat(&Token::RBracket, "']'")?;
                Ok(Type::Array(elem))
            }
            Token::Ident(s) => self.unknown_type(&s),
            // `f64[]` is the other spelling a user reaches for, and it is not this language's.
            // Naming the feature AND the spelling turns a puzzle into a one-line fix.
            other => self.err(format!(
                "expected type (f64|bool|i32|string|[f64]|[bool]|[i32]), found {} — an \
                 array type is written `[i32]`, not `i32[]`",
                other.shown()
            )),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        // The other re-entry point: an `if` or `while` body is a block, so nesting them
        // recurses here. Counted against the same budget as expressions (see `enter`).
        self.enter()?;
        let stmts = self.parse_block_body();
        self.depth -= 1;
        stmts
    }

    /// The body of a `while` or a `for`.
    fn parse_loop_body(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.loops += 1;
        let body = self.parse_block();
        self.loops -= 1;
        body
    }

    fn parse_block_body(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.eat(&Token::LBrace, "'{'")?;
        let mut stmts = Vec::new();
        while *self.peek() != Token::RBrace {
            if *self.peek() == Token::Eof {
                return self.err("unexpected end of input inside block (missing '}')");
            }
            stmts.push(self.parse_stmt()?);
        }
        self.eat(&Token::RBrace, "'}'")?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        match self.peek() {
            Token::If => self.parse_if(),
            Token::Else => self.err(
                "an `else` stands right after the `}` of the `if` it belongs to: \
                 `if c { … } else { … }`",
            ),
            Token::While => {
                self.pos += 1;
                let cond = self.parse_expr()?;
                let body = self.parse_loop_body()?;
                Ok(Stmt::While { cond, body })
            }
            // `try check(x)`. Whether the callee has a result is the typechecker's question.
            Token::Try => {
                let (callee, args) = self.parse_try_call()?;
                Ok(Stmt::TryCall {
                    dest: TryDest::Nothing,
                    callee,
                    args,
                })
            }
            Token::Return => {
                self.pos += 1;
                // Nothing separates statements, so only the end of the block says that no value
                // follows. After any other token one was expected, as before.
                if self.peek() == &Token::RBrace {
                    return Ok(Stmt::ReturnNothing);
                }
                if self.peek() == &Token::LParen && self.list_at(self.pos).0 {
                    let open = self.pos;
                    self.pos += 1;
                    let mut values = vec![self.parse_expr()?];
                    while self.peek() == &Token::Comma {
                        self.pos += 1;
                        values.push(self.parse_expr()?);
                    }
                    self.eat(&Token::RParen, "')' to close the list of results")?;
                    // `return (a, b) + 1`: said here, or the next statement would be told that
                    // it starts with a `+`.
                    if matches!(
                        self.peek(),
                        Token::Plus
                            | Token::Minus
                            | Token::Star
                            | Token::Slash
                            | Token::Percent
                            | Token::As
                    ) {
                        self.pos = open;
                        return self.err(Self::NOT_A_VALUE);
                    }
                    return Ok(Stmt::ReturnMany(values));
                }
                let e = self.parse_expr()?;
                if self.peek() == &Token::Comma {
                    return self
                        .err("several results are returned in parentheses: `return (a, b)`");
                }
                Ok(Self::one_value(TryDest::Return, e))
            }
            Token::Fail => {
                self.pos += 1;
                let code = self.ident("error code name")?;
                Ok(Stmt::Fail(code))
            }
            Token::Let => {
                self.pos += 1;
                // `let mut NAME` (DP-M1): one declaration keyword, `mut` as a modifier.
                let mutable = if self.peek() == &Token::Mut {
                    self.pos += 1;
                    true
                } else {
                    false
                };
                if self.peek() == &Token::LParen {
                    if mutable {
                        return self.err(Self::RECEIVED_IS_IMMUTABLE);
                    }
                    return self.parse_let_many();
                }
                let name = self.ident("variable name")?;
                self.refuse_annotation(if mutable { "let mut" } else { "let" }, &name)?;
                if self.peek() == &Token::Comma {
                    return self.err(format!(
                        "several results are received in parentheses: `let ({name}, b) = f(…)`"
                    ));
                }
                self.eat(&Token::Assign, "'='")?;
                let value = self.parse_expr()?;
                Ok(Self::one_value(TryDest::Let { name, mutable }, value))
            }
            // Assignment is the only statement that starts with an identifier, so one token
            // of lookahead (`ident` then `=`) is enough to tell it from a stray expression.
            Token::Ident(_) if self.peek_at(1) == &Token::Assign => {
                let name = self.ident("variable name")?;
                self.pos += 1; // '='
                let value = self.parse_expr()?;
                Ok(Self::one_value(TryDest::Assign(name), value))
            }
            // `for` is not a keyword: no other statement starts with it, so nothing else has to
            // give the name up.
            Token::Ident(name) if name == "for" => {
                self.pos += 1;
                self.parse_for()
            }
            // No keyword either: `fn break(…)` and what calls it are older than the statement.
            Token::Ident(name) if name == "break" => self.parse_break(),
            Token::Ident(name) if name == "continue" => self.err(
                "`continue` is not in Mathless yet — put the rest of the loop body in an `if` \
                 with the opposite condition",
            ),
            Token::Ident(name) if name == "foreach" => self.err(Self::FOR_COUNTS),
            // Control flow the language does not have yet arrives here as a plain identifier,
            // so the fallback below names the token instead of the gap — the same defect the
            // top level had (#144).
            Token::Ident(name) if Self::unsupported_statement(name).is_some() => {
                let gap = Self::unsupported_statement(name).expect("checked in the guard");
                self.err(format!(
                    "{gap} are not in Mathless yet — a statement is if, while, for, break, \
                     return, fail, let, or an assignment"
                ))
            }
            // `result[i] = v` — write one element of an array return (SPEC-array-return §2.4).
            //
            // This arm sits BEFORE the borrowed-array arm below, which would otherwise claim
            // it: that arm fires on `Ident LBracket` and would tell the author `result` is a
            // read-only parameter, which is a true sentence about the wrong thing.
            //
            // `result` is matched here as an ordinary identifier, not a keyword (DP-R7), so
            // `let result = 0` keeps working in a function that returns a scalar. Whether the
            // name means the return buffer is a question about the RETURN TYPE, and the parser
            // does not know types — typeck answers it.
            Token::Ident(name) if name == RESULT && self.peek_at(1) == &Token::LBracket => {
                self.pos += 2;
                let index = self.parse_expr()?;
                self.eat(&Token::RBracket, "`]` after the index of `result[i]`")?;
                self.eat(&Token::Assign, "`=` — `result[i]` is written, never read")?;
                let value = self.parse_expr()?;
                Ok(Stmt::ResultSet { index, value })
            }
            // `result <expr>` — declare the length of an array return.
            //
            // The guard is what keeps `result` a normal name: a following `=` means this is an
            // ordinary assignment to a local called `result`, and a following `[` was handled
            // above. Anything else starts an expression, so the author wrote the declaration.
            Token::Ident(name)
                if name == RESULT
                    && self.peek_at(1) != &Token::Assign
                    && self.peek_at(1) != &Token::LBracket =>
            {
                self.pos += 1;
                let n = self.parse_expr()?;
                Ok(Stmt::ResultLen(n))
            }
            // `xs[i] = v` — write one element of a list. Whether `xs` is one is the
            // typechecker's to say.
            Token::Ident(_) if self.peek_at(1) == &Token::LBracket => {
                let name = self.ident("the name of a list")?;
                self.pos += 1; // '['
                let index = self.parse_expr()?;
                if self.peek() == &Token::DotDot {
                    return self.err_as_written(format!(
                        "a range of elements is not written at once — a list is written one \
                         element at a time: `for i in a..b {{ {name}[i] = … }}`"
                    ));
                }
                self.eat(&Token::RBracket, "`]` after the index")?;
                if let Some(op) = self.compound_assignment(0) {
                    return self.err(format!(
                        "compound assignment (`{op}=`) is not in Mathless yet — write \
                         `{name}[…] = {name}[…] {op} …`"
                    ));
                }
                self.eat(
                    &Token::Assign,
                    "`=` — an element is read inside an expression",
                )?;
                let value = self.parse_expr()?;
                Ok(Stmt::SetElem { name, index, value })
            }
            // `check(x)` alone: read so that the typechecker can say what the line needs. Not
            // `unless (x) {`, which is a word of another language and no call.
            Token::Ident(_)
                if self.peek_at(1) == &Token::LParen
                    && self
                        .toks
                        .get(self.list_at(self.pos + 1).1 + 1)
                        .is_none_or(|t| t.tok != Token::LBrace) =>
            {
                let callee = self.ident("function name")?;
                self.pos += 1; // '('
                let args = self.parse_args()?;
                Ok(Stmt::Call { callee, args })
            }
            // `t += a`: a known gap (LANGUAGE.md), which otherwise fell to the fallback below
            // and was reported as the identifier `t`.
            Token::Ident(name) if self.compound_assignment(1).is_some() => {
                let name = name.clone();
                let op = self.compound_assignment(1).expect("checked in the guard");
                self.err(format!(
                    "compound assignment (`{op}=`) is not in Mathless yet — write \
                     `{name} = {name} {op} …`"
                ))
            }
            // `(a, b) = f(…)`, or `(a, b)` alone as another language ends a function.
            Token::LParen if self.list_at(self.pos).0 => {
                let (_, close) = self.list_at(self.pos);
                let assigned = self.toks.get(close + 1).map(|t| &t.tok) == Some(&Token::Assign);
                self.err(if assigned {
                    Self::RECEIVE_THEN_ASSIGN
                } else {
                    Self::NOT_A_VALUE
                })
            }
            // The same after a line that ends in a name: nothing separates statements, so
            // `let x = n` and then `(a, b) = f(n)` was read as the call `n(a, b)`, and the `=`
            // is where that stops making sense.
            Token::Assign if self.called_with_a_list_before() => self.err(format!(
                "{} — the line before ends in a name, so `(` was read as its call",
                Self::RECEIVE_THEN_ASSIGN
            )),
            Token::Semicolon => self.err(Self::NO_SEPARATOR),
            // `f(xs)[0]` and `xs[0..n][1]`: the value before it ended, and an index was meant.
            Token::LBracket
                if self.pos > 0
                    && matches!(self.toks[self.pos - 1].tok, Token::RParen | Token::RBracket) =>
            {
                self.err(
                    "only a name is followed by `[…]` — give the list before it a name first, \
                     `let xs = …`, and read `xs[…]`",
                )
            }
            // The name is not what is wrong, the end after it is. That also lets the lexer speak
            // when it stopped there: `xs.push(1)` and `c.tier = 1` were told about `xs` and `c`.
            Token::Ident(name) if self.peek_at(1) == &Token::Eof => {
                let name = name.clone();
                self.pos += 1;
                self.err(format!("unexpected end of input after `{name}`"))
            }
            other => self.err(format!(
                "expected statement (if|while|for|break|return|fail|let|try|assignment), found {}",
                other.shown()
            )),
        }
    }

    /// The operator of `+=` and its kind, if one stands `ahead` tokens from here.
    fn compound_assignment(&self, ahead: usize) -> Option<&'static str> {
        if self.peek_at(ahead + 1) != &Token::Assign {
            return None;
        }
        match self.peek_at(ahead) {
            Token::Plus => Some("+"),
            Token::Minus => Some("-"),
            Token::Star => Some("*"),
            Token::Slash => Some("/"),
            Token::Percent => Some("%"),
            _ => None,
        }
    }

    /// Do the tokens just before the cursor read `name(a, b)`?
    fn called_with_a_list_before(&self) -> bool {
        let mut depth = 0u32;
        for i in (0..self.pos).rev() {
            match self.toks[i].tok {
                Token::RParen => depth += 1,
                _ if depth == 0 => return false,
                Token::LParen => {
                    depth -= 1;
                    if depth == 0 {
                        return i > 0
                            && matches!(self.toks[i - 1].tok, Token::Ident(_))
                            && self.list_at(i).0;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// What a header that is not `for NAME in …` is told, whatever it was.
    const FOR_COUNTS: &'static str = "a loop over a range is written `for i in 0..n { … }` — \
         `i` takes each value from 0 up to, but not including, `n`";

    /// `NAME in FROM..TO { … }`, after `for` (SPEC-for-range §2).
    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        if !matches!(self.peek_at(1), Token::Ident(word) if word == "in") {
            return self.err(Self::FOR_COUNTS);
        }
        let var = self.ident("the name of the loop variable")?;
        self.pos += 1; // `in`
        let from = self.parse_expr()?;
        if self.peek() != &Token::DotDot {
            // `for v in xs` (DP-J6). The parser does not know whether the name is an array, so
            // the message says when each half applies.
            return match &from {
                Expr::Var(name) => self.err(format!(
                    "`for` needs a range: `for i in 0..{name} {{ … }}` counts up to, but not \
                     including, `{name}`. If `{name}` is an array, walk its indices — \
                     `for i in 0..len({name})`, reading `{name}[i]`"
                )),
                _ => self.err(Self::FOR_COUNTS),
            };
        }
        self.pos += 1;
        if self.peek() == &Token::Assign {
            return self.err(
                "there is no `..=` in Mathless — the end of a range is not visited, so to \
                 include `b` write `a..b + 1`",
            );
        }
        let to = self.parse_expr()?;
        let body = self.parse_loop_body()?;
        Ok(Stmt::For {
            var,
            from,
            to,
            body,
        })
    }

    /// `..to]`, after `name[from` (SPEC-growing-lists §2.2).
    fn parse_part(&mut self, name: String, from: Expr) -> Result<Expr, ParseError> {
        self.pos += 1; // `..`
        match self.peek() {
            Token::Assign => self.err(format!(
                "there is no `..=` in Mathless — the element at the end of a range is not in the \
                 part, so to include the one at `b` write `{name}[a..b + 1]`, or for a string \
                 `byte_slice({name}, a, b + 1)`"
            )),
            Token::RBracket => self.err(format!(
                "a part of an array has both ends written — up to its last element it is \
                 `{name}[from..len({name})]`, or for a string \
                 `byte_slice({name}, from, byte_len({name}))`"
            )),
            _ => {
                let to = self.parse_expr()?;
                self.eat(&Token::RBracket, "`]` after the end of a part")?;
                Ok(Expr::Part {
                    name,
                    from: Box::new(from),
                    to: Box::new(to),
                })
            }
        }
    }

    /// `break`, at the word (SPEC-break §2.3).
    fn parse_break(&mut self) -> Result<Stmt, ParseError> {
        if self.loops == 0 {
            return self.err_as_written(
                "`break` ends a loop, and there is none around it here — to end the function, \
                 use `return`",
            );
        }
        self.pos += 1;
        match self.peek() {
            Token::RBrace => Ok(Stmt::Break),
            Token::Semicolon => self.err(Self::NO_SEPARATOR),
            Token::Eof => self.err("unexpected end of input after `break` (missing '}')"),
            _ => self.err_as_written(
                "`break` is the last statement of its block and takes no number and no name — it \
                 ends the innermost loop around it. To leave several loops at once, put them in \
                 a function of their own and `return` from it",
            ),
        }
    }

    /// `if` as a statement, with every `else` that belongs to it.
    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        self.pos += 1; // 'if'
        let cond = self.parse_expr()?;
        let body = self.parse_block()?;
        let other = match self.after_branch()? {
            AfterBranch::Nothing => Vec::new(),
            AfterBranch::Else => self.parse_block()?,
            AfterBranch::ElseIf => {
                self.enter()?;
                let next = self.parse_if();
                self.depth -= 1;
                vec![next?]
            }
        };
        Ok(Stmt::If { cond, body, other })
    }

    /// `if` where a value stands. The caller has charged the level its node adds; it is released
    /// with the whole expression, like every other node's (see [`Self::parse_expr`]).
    fn parse_value_if(&mut self) -> Result<Expr, ParseError> {
        self.pos += 1; // 'if'
        let cond = Box::new(self.parse_expr()?);
        let then = Box::new(self.parse_value_branch()?);
        let other =
            match self.after_branch()? {
                AfterBranch::Nothing => return self.err_as_written(
                    "an `if` that gives a value has no value when its condition is false — add \
                     `else { … }` with the value to use then",
                ),
                AfterBranch::Else => self.parse_value_branch()?,
                AfterBranch::ElseIf => {
                    self.enter()?;
                    self.parse_value_if()?
                }
            };
        Ok(Expr::If {
            cond,
            then,
            other: Box::new(other),
        })
    }

    /// `{ <expr> }`: one branch of an `if` that gives a value.
    fn parse_value_branch(&mut self) -> Result<Expr, ParseError> {
        const ONE: &str = "each branch of an `if` that gives a value holds one expression and \
             nothing else. Where a branch needs statements, use an `else` statement and assign or \
             return in each: `if c { … } else { … }`";
        self.eat(&Token::LBrace, "'{'")?;
        if matches!(
            self.peek(),
            Token::RBrace | Token::Let | Token::Return | Token::Fail | Token::While
        ) {
            return self.err_as_written(ONE);
        }
        let value = self.parse_expr()?;
        match self.peek() {
            Token::RBrace => {
                self.pos += 1;
                Ok(value)
            }
            Token::Semicolon => self.err(Self::NO_SEPARATOR),
            Token::Eof => self.err("unexpected end of input inside a branch (missing '}')"),
            _ => self.err(ONE),
        }
    }

    /// What stands after the `}` of a branch, with the `else` consumed.
    fn after_branch(&mut self) -> Result<AfterBranch, ParseError> {
        match self.peek() {
            Token::Else => self.pos += 1,
            // Ordinary names, so `elif = 1` is still an assignment.
            Token::Ident(word)
                if matches!(word.as_str(), "elif" | "elsif" | "elseif")
                    && !matches!(self.peek_at(1), Token::Assign | Token::LBracket) =>
            {
                return self.err(format!(
                    "`{word}` is not in Mathless — another condition is `else if c {{ … }}`"
                ));
            }
            _ => return Ok(AfterBranch::Nothing),
        }
        match self.peek() {
            Token::If => Ok(AfterBranch::ElseIf),
            Token::LBrace => Ok(AfterBranch::Else),
            other => self.err(format!(
                "after `else` comes another condition, `else if c {{ … }}`, or the last branch, \
                 `else {{ … }}` — found {}",
                other.shown()
            )),
        }
    }

    /// `return <e>`, `let x = <e>` or `x = <e>`. A `try` call that is the whole expression makes
    /// the statement form of DP-F2; inside a larger one it stays [`Expr::TryCall`].
    fn one_value(dest: TryDest, value: Expr) -> Stmt {
        match (value, dest) {
            (Expr::TryCall { name, args }, dest) => Stmt::TryCall {
                dest,
                callee: name,
                args,
            },
            (value, TryDest::Return) => Stmt::Return(value),
            (value, TryDest::Let { name, mutable }) => Stmt::Let {
                name,
                value,
                mutable,
            },
            (value, TryDest::Assign(name)) => Stmt::Assign { name, value },
            (_, TryDest::Nothing) => unreachable!("`try f(…)` alone is built where it is read"),
        }
    }

    /// `try IDENT ( args )` — the ONLY shape `try` accepts (DP-F3).
    ///
    /// WHERE it may stand is the typechecker's to say, because the answer depends on what the
    /// callee returns: text is a piece of a returned text, anything else is received first.
    ///
    /// Only a CALL may follow. `try x` or `try (a + b)` is refused here with a message that
    /// says what `try` is for, rather than failing later as a type error about something else.
    fn parse_try_call(&mut self) -> Result<(String, Vec<Expr>), ParseError> {
        self.pos += 1; // `try`
        let Token::Ident(_) = self.peek() else {
            return self.err(format!(
                "`try` must be followed by a call to a fallible function, as in \
                 `let x = try f(a)` — found {}",
                self.peek().shown()
            ));
        };
        let callee = self.ident("function name")?;
        if self.peek() != &Token::LParen {
            return self.err(format!(
                "`try {callee}` must be a call — write `try {callee}(…)`. `try` marks a call \
                 whose failure exits this function; it is not a prefix on a value"
            ));
        }
        self.pos += 1; // '('
        let args = self.parse_args()?;
        Ok((callee, args))
    }

    /// The arguments of a call, from after its `(` to past its `)`.
    fn parse_args(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if self.peek() != &Token::RParen {
            loop {
                args.push(self.parse_expr()?);
                if self.peek() == &Token::Comma {
                    self.pos += 1;
                    continue;
                }
                break;
            }
        }
        self.eat(&Token::RParen, "')' to close the argument list")?;
        Ok(args)
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        // The one re-entry point for nested expressions: `(e)`, a call argument and a `try`
        // argument all come back through here.
        //
        // It releases the WHOLE expression's budget, not one level. The precedence chain below
        // does not recurse into itself — that much of the old comment was true — but it does
        // build, and the levels of what it has built stay charged through `wrap` for as long as
        // the expression is under construction. Restoring the saved depth is what hands the
        // budget back to the next sibling expression.
        self.enter()?;
        let outer = self.depth - 1;
        let e = self.parse_or();
        self.depth = outer;
        e
    }

    /// `or := and ('||' and)*` — the loosest binding level.
    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut lhs = self.parse_and()?;
        while self.peek() == &Token::OrOr {
            self.pos += 1;
            lhs = self.wrap(BinOp::Or, lhs, start, Self::parse_and)?;
        }
        Ok(lhs)
    }

    /// `and := compare ('&&' compare)*` — tighter than `||`, looser than comparison, as in
    /// every C-family language (D15, SPEC-logical-ops DP-B4).
    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut lhs = self.parse_compare()?;
        while self.peek() == &Token::AndAnd {
            self.pos += 1;
            lhs = self.wrap(BinOp::And, lhs, start, Self::parse_compare)?;
        }
        Ok(lhs)
    }

    fn parse_compare(&mut self) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Token::Lt => BinOp::Lt,
                Token::Gt => BinOp::Gt,
                Token::Le => BinOp::Le,
                Token::Ge => BinOp::Ge,
                Token::EqEq => BinOp::Eq,
                Token::Ne => BinOp::Ne,
                _ => break,
            };
            self.pos += 1;
            lhs = self.wrap(op, lhs, start, Self::parse_add)?;
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            lhs = self.wrap(op, lhs, start, Self::parse_mul)?;
        }
        Ok(lhs)
    }

    /// `unary := ('-' | '!') unary | primary` — the tightest layer above `primary`, and
    /// right-recursive so `- -x` and `!!b` parse (SPEC-unary DP-U3).
    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let op = match self.peek() {
            Token::Minus => UnOp::Neg,
            Token::Bang => UnOp::Not,
            _ => return self.parse_primary(),
        };
        self.pos += 1;
        // Charged like a binary wrap: `- - - - x` recurses here AND stacks one node per `-`,
        // so it spends both resources. Measured before this: 2 000 of them exited 127.
        self.enter()?;
        let operand = self.parse_unary()?;
        Ok(Expr::Unary {
            op,
            operand: Box::new(operand),
        })
    }

    /// `cast := unary ('as' type)*` — binds LOOSER than unary and tighter than `*` and `/`,
    /// so `-x as f64` is `(-x) as f64` and `a as f64 * b` casts only `a`. This is the
    /// Rust/C#/Kotlin layering (DP-N1, reversed 2026-08-31): the old Mathless binding put
    /// `as` below unary, which agreed everywhere except `i32::MIN` — where it silently gave
    /// the opposite sign. Left-associative, so `x as i32 as f64` chains.
    fn parse_cast(&mut self) -> Result<Expr, ParseError> {
        let mut e = self.parse_unary()?;
        while self.peek() == &Token::As {
            self.pos += 1;
            let to = self.parse_type()?;
            // A cast chain is a loop like the binary levels, and stacks a node per `as`.
            self.enter()?;
            e = Expr::Cast {
                to,
                operand: Box::new(e),
            };
        }
        Ok(e)
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut lhs = self.parse_cast()?;
        loop {
            let op = match self.peek() {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                Token::Percent => BinOp::Rem,
                _ => break,
            };
            self.pos += 1;
            lhs = self.wrap(op, lhs, start, Self::parse_cast)?;
        }
        Ok(lhs)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.peek().clone() {
            Token::Number(n) => {
                self.pos += 1;
                Ok(Expr::Number(n))
            }
            Token::Str(s) => {
                self.pos += 1;
                Ok(Expr::Str(s))
            }
            Token::Int(n) => {
                self.pos += 1;
                Ok(Expr::Int(n))
            }
            Token::True => {
                self.pos += 1;
                Ok(Expr::Bool(true))
            }
            Token::False => {
                self.pos += 1;
                Ok(Expr::Bool(false))
            }
            Token::Ident(s) => {
                self.pos += 1;
                // `name(` is a call; a bare `name` is a variable.
                if self.peek() == &Token::LParen {
                    self.pos += 1;
                    let args = self.parse_args()?;
                    return Ok(Expr::Call { name: s, args });
                }
                // `name[i]` is an index, and `name[a..b]` a part. Only a NAME can be indexed: an
                // array is a parameter or a list, and both have one.
                if self.peek() == &Token::LBracket {
                    self.pos += 1;
                    if self.peek() == &Token::DotDot {
                        return self.err_as_written(format!(
                            "a part of an array has both ends written — from the front it is \
                             `{s}[0..to]`, or for a string `byte_slice({s}, 0, to)`"
                        ));
                    }
                    let index = self.parse_expr()?;
                    if self.peek() == &Token::DotDot {
                        return self.parse_part(s, index);
                    }
                    self.eat(&Token::RBracket, "']' to close the index")?;
                    return Ok(Expr::Index {
                        name: s,
                        index: Box::new(index),
                    });
                }
                Ok(Expr::Var(s))
            }
            Token::Try => {
                let (name, args) = self.parse_try_call()?;
                Ok(Expr::TryCall { name, args })
            }
            Token::LParen => {
                let open = self.pos;
                self.pos += 1;
                let e = self.parse_expr()?;
                if self.peek() == &Token::Comma {
                    self.pos = open;
                    return self.err(Self::NOT_A_VALUE);
                }
                self.eat(&Token::RParen, "')'")?;
                Ok(e)
            }
            // Three known gaps met in expression position, each reported by name rather than
            // as the token that happened to be next.
            Token::Lt | Token::Gt
                if self.pos > 0 && self.toks[self.pos - 1].tok == *self.peek() =>
            {
                let op = if *self.peek() == Token::Lt {
                    "<<"
                } else {
                    ">>"
                };
                self.err(format!(
                    "bit shift `{op}` is not in Mathless yet — bit operators are a known gap \
                     (LANGUAGE.md). Multiply or divide by a power of two instead"
                ))
            }
            Token::If => {
                self.enter()?;
                self.parse_value_if()
            }
            Token::LBracket => {
                let open = self.pos;
                self.pos += 1;
                if self.peek() != &Token::RBracket {
                    let value = Box::new(self.parse_expr()?);
                    if self.peek() == &Token::Semicolon {
                        self.pos += 1;
                        let length = Box::new(self.parse_expr()?);
                        self.eat(&Token::RBracket, "`]` after the length of a new list")?;
                        return Ok(Expr::NewList { value, length });
                    }
                }
                // `[]`, `[1, 2, 3]`: the elements of a list are not written out.
                self.pos = open;
                self.err(format!(
                    "array literals are not in Mathless yet — {A_NEW_LIST}"
                ))
            }
            other => self.err(format!("expected expression, found {}", other.shown())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    #[test]
    fn parses_let_mut_and_assignment_as_distinct_statements() {
        // WM2: `let mut` sets the mutable flag; a bare `ident =` is an assignment statement.
        let m =
            parse(tokenize("export fn f() -> f64 { let mut x = 1.0 x = 2.0 return x }").unwrap())
                .expect("parse");
        let body = &m.functions[0].body;
        assert!(
            matches!(&body[0], Stmt::Let { name, mutable: true, .. } if name == "x"),
            "{body:?}"
        );
        assert!(
            matches!(&body[1], Stmt::Assign { name, .. } if name == "x"),
            "{body:?}"
        );
        // Without `mut` the same declaration is immutable.
        let m = parse(tokenize("export fn f() -> f64 { let x = 1.0 return x }").unwrap()).unwrap();
        assert!(
            matches!(&m.functions[0].body[0], Stmt::Let { mutable: false, .. }),
            "plain `let` stays immutable"
        );
    }

    #[test]
    fn an_identifier_that_is_not_followed_by_assign_is_not_a_statement() {
        // One token of lookahead: `x` alone must not be mistaken for an assignment.
        let err = parse(tokenize("export fn f() -> f64 { x return 1.0 }").unwrap()).unwrap_err();
        assert!(format!("{err:?}").contains("expected statement"), "{err:?}");
    }

    #[test]
    fn parses_while_as_a_statement_with_a_block_body() {
        // WW2: same shape as `if` — condition without parens, block body.
        let m = parse(
            tokenize("export fn f(b: bool) -> i32 { while b { let x = 1 } return 0 }").unwrap(),
        )
        .expect("parse");
        let body = &m.functions[0].body;
        assert!(
            matches!(&body[0], Stmt::While { body, .. } if body.len() == 1),
            "{body:?}"
        );
    }

    #[test]
    fn a_keyword_used_as_a_name_is_named_in_the_error() {
        // A keyword never reaches `reserved.rs` (the lexer claimed it), so the parser has to
        // say why. Applies to every keyword, not just the newly-added `mut`.
        for (src, kw) in [
            ("export fn f(mut: f64) -> f64 { return 0.0 }", "mut"),
            ("export fn f(let: f64) -> f64 { return 0.0 }", "let"),
            ("export fn f() -> f64 { let if = 1.0 return 1.0 }", "if"),
            ("export fn f(as: f64) -> f64 { return 0.0 }", "as"),
        ] {
            let err = parse(tokenize(src).unwrap()).unwrap_err();
            let msg = format!("{err:?}");
            assert!(
                msg.contains(&format!("keyword `{kw}`")),
                "should name the keyword: {msg}"
            );
        }
        // `let mut = 1.0` is a *missing name*, not a keyword-as-name: `mut` was consumed as
        // the mutability modifier. The diagnostic should stay the plain one.
        let err = parse(tokenize("export fn f() -> f64 { let mut = 1.0 return 1.0 }").unwrap())
            .unwrap_err();
        assert!(
            format!("{err:?}").contains("expected variable name"),
            "{err:?}"
        );
    }

    #[test]
    fn peek_and_err_are_bounds_safe_past_the_end() {
        // Defensive: the token stream always ends in `Eof` and the parser stops there, but an
        // over-advanced `pos` must not index out of bounds / panic.
        let mut p = Parser::new(tokenize("export fn f() -> f64 { return 1.0 }").unwrap());
        p.pos = 9999;
        assert_eq!(*p.peek(), Token::Eof, "peek past the end returns Eof");
        // `eat` mismatches → calls `err`, which must also be bounds-safe (not index `pos`).
        let r: Result<(), ParseError> = p.eat(&Token::Fn, "'fn'");
        assert!(r.is_err(), "eat past the end errors instead of panicking");
    }
}
