//! Lexer for the Mathless MVP subset. Tracks line/col so the parser can report
//! positions. Skips whitespace and `// line comments`.

// Exempt from the crate-wide `wildcard_enum_match_arm` deny (compiler/Cargo.toml).
//
// The wildcard here is `_ => Token::Ident(s)`: a word that is no keyword is an identifier.
// That builds a TOKEN, not an artifact — the identifier then goes through every check in
// `reserved.rs` and `typeck` before any emitter sees it. The deny is aimed at the sites
// between the IR and an emitted `.dll`/`.h`/`.pas`/`.lib`, which is where the measured
// failure was silent (see the note in compiler/Cargo.toml).
//
// Its limit is that adding a keyword to the `match` above and forgetting it here would make
// the word lex as an identifier rather than as the new keyword. That is a real gap and the
// lint would not close it either way, because the arm it needs is on the string, not on the
// enum.
#![allow(clippy::wildcard_enum_match_arm)]

use crate::error::ParseError;

#[derive(Debug, PartialEq, Clone)]
pub enum Token {
    // keywords
    Export,
    Fn,
    If,
    Else,
    Return,
    True,
    False,
    Error,
    Fail,
    /// `try` — the call-site marker for a fallible callee (SPEC-fallible-calls DP-F1).
    Try,
    Let,
    Mut,
    /// `out` — marks a caller-allocates out-parameter (SPEC-out-params).
    Out,
    While,
    As,
    // atoms
    Ident(String),
    /// A float literal (has a decimal point), e.g. `0.9`.
    Number(f64),
    /// An integer literal (no decimal point), e.g. `12`.
    Int(i64),
    /// `"…"` — an ASCII, unescaped string literal (SPEC-string-input DP-S4).
    Str(String),
    // punctuation
    Arrow,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Colon,
    /// `;` — between the value and the length of a new list, and nowhere else.
    Semicolon,
    /// `[` / `]` — an array type (`[i32]`) or an index (`xs[i]`), SPEC-array-input.
    LBracket,
    RBracket,
    Assign,
    Bang,
    // operators
    Plus,
    Minus,
    Star,
    Slash,
    /// `%` — remainder (SPEC-i32-division). i32 only; sits with `*` and `/`.
    Percent,
    /// `..` — between the bounds of a `for`, and nowhere else (SPEC-for-range). The parser
    /// refuses it everywhere else, because only the parser knows where it is.
    DotDot,
    Lt,
    Gt,
    Le,
    Ge,
    EqEq,
    Ne,
    AndAnd,
    OrOr,
    Eof,
}

impl Token {
    /// This token as a message shows it: the way the source spells it, in backticks. A number is
    /// shown by its value, so `0.90` reads `0.9`. No wildcard, so a new token has to say how it
    /// is written instead of showing its variant name.
    pub fn shown(&self) -> String {
        let text = match self {
            Token::Eof => return "the end of the file".to_string(),
            // It can be any length, so it is described rather than repeated.
            Token::Str(_) => return "a string literal".to_string(),
            Token::Int(i) => return format!("`{i}`"),
            // Plain `{x}` prints `2.0` as `2`, which is the other type.
            Token::Number(x) if x.fract() == 0.0 => return format!("`{x:.1}`"),
            Token::Number(x) => return format!("`{x}`"),
            Token::Ident(name) => name.as_str(),
            Token::Export => "export",
            Token::Fn => "fn",
            Token::If => "if",
            Token::Else => "else",
            Token::Return => "return",
            Token::True => "true",
            Token::False => "false",
            Token::Error => "error",
            Token::Fail => "fail",
            Token::Try => "try",
            Token::Let => "let",
            Token::Mut => "mut",
            Token::Out => "out",
            Token::While => "while",
            Token::As => "as",
            Token::Arrow => "->",
            Token::LParen => "(",
            Token::RParen => ")",
            Token::LBrace => "{",
            Token::RBrace => "}",
            Token::Comma => ",",
            Token::Colon => ":",
            Token::Semicolon => ";",
            Token::LBracket => "[",
            Token::RBracket => "]",
            Token::Assign => "=",
            Token::Bang => "!",
            Token::Plus => "+",
            Token::Minus => "-",
            Token::Star => "*",
            Token::Slash => "/",
            Token::Percent => "%",
            Token::DotDot => "..",
            Token::Lt => "<",
            Token::Gt => ">",
            Token::Le => "<=",
            Token::Ge => ">=",
            Token::EqEq => "==",
            Token::Ne => "!=",
            Token::AndAnd => "&&",
            Token::OrOr => "||",
        };
        format!("`{text}`")
    }

    /// The surface spelling, if this token is a keyword. Lets the parser say "`mut` is a
    /// keyword" instead of dumping the `Debug` variant name at the user.
    pub fn keyword_text(&self) -> Option<&'static str> {
        match self {
            Token::Export => Some("export"),
            Token::Fn => Some("fn"),
            Token::If => Some("if"),
            Token::Else => Some("else"),
            Token::Return => Some("return"),
            Token::True => Some("true"),
            Token::False => Some("false"),
            Token::Error => Some("error"),
            Token::Fail => Some("fail"),
            Token::Try => Some("try"),
            Token::Let => Some("let"),
            Token::Mut => Some("mut"),
            Token::Out => Some("out"),
            Token::While => Some("while"),
            Token::As => Some("as"),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub struct Spanned {
    pub tok: Token,
    pub line: usize,
    pub col: usize,
}

/// The word these characters start with, which is empty when they start with something else.
fn word_at(chars: &[char]) -> String {
    let word = chars
        .iter()
        .take_while(|c| c.is_alphanumeric() || **c == '_');
    word.collect()
}

pub fn tokenize(src: &str) -> Result<Vec<Spanned>, ParseError> {
    match tokenize_partial(src) {
        (tokens, None) => Ok(tokens),
        (_, Some(e)) => Err(e),
    }
}

/// Everything lexed before the first bad character, plus that error if there was one.
///
/// The whole file is lexed before the parser sees a single token, so a bad CHARACTER late in
/// the source hides a real error EARLY in it: `struct P { x: i32 }` on line 1 with a `p.x` on
/// line 2 reported the `.`, because the struct is only wrong to the *parser* and the parser
/// never ran (STATUS §9-2, measured). Returning the prefix lets the caller parse it anyway and
/// keep whichever error comes first in the file.
///
/// The prefix always ends with `Eof`, so the parser cannot run off the end of it.
pub fn tokenize_partial(src: &str) -> (Vec<Spanned>, Option<ParseError>) {
    /// Stop lexing here: close the prefix with `Eof` so it is parseable on its own, and hand
    /// back the error beside it.
    fn stop(mut out: Vec<Spanned>, e: ParseError) -> (Vec<Spanned>, Option<ParseError>) {
        out.push(Spanned {
            tok: Token::Eof,
            line: e.line,
            col: e.col,
        });
        (out, Some(e))
    }

    // A leading byte-order mark is what a Windows editor writes by default, and it is not an
    // error in the source — it is an encoding artefact in front of it. Left in, it reached the
    // unexpected-character arm and the compiler refused a perfectly good file while quoting a
    // character the user cannot see.
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);

    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut out: Vec<Spanned> = Vec::new();

    while i < chars.len() {
        let c = chars[i];

        // newlines / whitespace
        if c == '\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if c == ' ' || c == '\t' || c == '\r' {
            i += 1;
            col += 1;
            continue;
        }
        // line comment
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        let (sl, sc) = (line, col);

        // two-char operators (check before single-char)
        if c == '-' && i + 1 < chars.len() && chars[i + 1] == '>' {
            out.push(Spanned {
                tok: Token::Arrow,
                line: sl,
                col: sc,
            });
            i += 2;
            col += 2;
            continue;
        }
        // `&&` / `||`. The single-character forms are deliberately NOT tokens: bitwise
        // operators are out of scope, so `&` and `|` fall through to the error path below,
        // which names the operator the writer almost certainly meant.
        if (c == '&' || c == '|') && i + 1 < chars.len() && chars[i + 1] == c {
            out.push(Spanned {
                tok: if c == '&' { Token::AndAnd } else { Token::OrOr },
                line: sl,
                col: sc,
            });
            i += 2;
            col += 2;
            continue;
        }
        if i + 1 < chars.len() && chars[i + 1] == '=' {
            let two = match c {
                '<' => Some(Token::Le),
                '>' => Some(Token::Ge),
                '=' => Some(Token::EqEq),
                '!' => Some(Token::Ne),
                _ => None,
            };
            if let Some(tok) = two {
                out.push(Spanned {
                    tok,
                    line: sl,
                    col: sc,
                });
                i += 2;
                col += 2;
                continue;
            }
        }

        // single-char punctuation / operators
        let single = match c {
            '(' => Some(Token::LParen),
            ')' => Some(Token::RParen),
            '[' => Some(Token::LBracket),
            ']' => Some(Token::RBracket),
            '{' => Some(Token::LBrace),
            '}' => Some(Token::RBrace),
            ',' => Some(Token::Comma),
            ':' => Some(Token::Colon),
            ';' => Some(Token::Semicolon),
            '=' => Some(Token::Assign),
            '!' => Some(Token::Bang),
            '+' => Some(Token::Plus),
            '-' => Some(Token::Minus),
            '*' => Some(Token::Star),
            '/' => Some(Token::Slash),
            '%' => Some(Token::Percent),
            '<' => Some(Token::Lt),
            '>' => Some(Token::Gt),
            _ => None,
        };
        if let Some(tok) = single {
            out.push(Spanned {
                tok,
                line: sl,
                col: sc,
            });
            i += 1;
            col += 1;
            continue;
        }

        // string literal: `"…"`, plain ASCII, no escapes (SPEC-string-input DP-S4).
        //
        // No escapes means `"` cannot appear inside one, which is fine for the classification
        // codes this exists for. `\` is rejected loudly rather than passed through, so a
        // source that expects `\n` to mean a newline fails instead of silently comparing a
        // backslash. ASCII-only keeps STATUS section 6's existing rule (non-ASCII in a
        // generated artifact trips MSVC C4819 under `/WX`) narrow rather than widening it.
        if c == '"' {
            let (line0, col0) = (line, col);
            i += 1;
            col += 1;
            let mut s = String::new();
            loop {
                let Some(&ch) = chars.get(i) else {
                    return stop(
                        out,
                        ParseError::new(
                            "unterminated string literal — a string must close on the same line",
                            line0,
                            col0,
                        ),
                    );
                };
                match ch {
                    '"' => {
                        i += 1;
                        col += 1;
                        break;
                    }
                    '\n' => {
                        return stop(
                            out,
                            ParseError::new(
                                "unterminated string literal — a string must close on the \
                                 same line",
                                line0,
                                col0,
                            ),
                        )
                    }
                    '\\' => {
                        return stop(
                            out,
                            ParseError::new(
                                "escapes are not supported in a string literal yet — `\\` has \
                                 no meaning here, so it would silently be a backslash",
                                line,
                                col,
                            ),
                        )
                    }
                    // Non-ASCII is NOT rejected here any more (`SPEC-non-ascii-literals`).
                    //
                    // The old message blamed MSVC C4819 on "generated artifacts", and that was
                    // measured wrong: a literal's text reaches neither the `.h` nor the `.pas`
                    // (zero occurrences in both, STATUS §9-51). What is real is narrower and
                    // depends on POSITION, which a lexer cannot see — so the rule moved to
                    // `ir::non_ascii_literal_outside_output`, which knows whether the bytes are
                    // being written out or compared against a host's.
                    //
                    // Escapes and control characters are still refused, immediately above and
                    // below: those are about what the LITERAL may contain, not where it sits.
                    // A control character is ASCII, so the guard above lets it through — and
                    // NUL is the one that bites. codegen lowers a literal to `b"…\0"`, a C
                    // string that ENDS at the first NUL, so `s == "a\0b"` compared ONE byte
                    // where the author wrote three. That is a silent wrong answer at the ABI,
                    // which is the class this repository refuses to ship; the rest of the C0
                    // range goes with it because none of it can be typed on purpose here and
                    // all of it travels invisibly through a header.
                    c if c.is_ascii_control() => {
                        return stop(
                            out,
                            ParseError::new(
                                format!(
                                    "control character U+{:04X} in a string literal — it would \
                                     travel invisibly into the generated header, and a NUL \
                                     would silently cut the string short at the C ABI",
                                    c as u32
                                ),
                                line,
                                col,
                            ),
                        )
                    }
                    c => {
                        s.push(c);
                        i += 1;
                        col += 1;
                    }
                }
            }
            out.push(Spanned {
                tok: Token::Str(s),
                line: line0,
                col: col0,
            });
            continue;
        }

        if c == '.' && chars.get(i + 1) == Some(&'.') {
            if chars.get(i + 2) == Some(&'.') {
                return stop(
                    out,
                    ParseError::new("a range is written with two dots: `a..b`", line, col),
                );
            }
            out.push(Spanned {
                tok: Token::DotDot,
                line,
                col,
            });
            i += 2;
            col += 2;
            continue;
        }

        // number: digits with an optional single fractional part. A decimal point makes it a
        // float (`f64`); without one it is an integer literal (`i32`, carried as `i64` here).
        if c.is_ascii_digit() {
            let mut s = String::new();
            while i < chars.len() && chars[i].is_ascii_digit() {
                s.push(chars[i]);
                i += 1;
                col += 1;
            }
            let mut has_dot = false;
            // The dot of `0.5` or `1.`, not the first dot of the range `0..n`.
            if i < chars.len() && chars[i] == '.' && chars.get(i + 1) != Some(&'.') {
                has_dot = true;
                s.push('.');
                i += 1;
                col += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    s.push(chars[i]);
                    i += 1;
                    col += 1;
                }
            }
            let tok = if has_dot {
                let Ok(n) = s.parse::<f64>() else {
                    return stop(
                        out,
                        ParseError::new(format!("invalid number '{s}'"), sl, sc),
                    );
                };
                // `f64::from_str` yields `inf` on overflow (never `Err`); reject it so codegen
                // never emits an invalid `inff64`. (NaN is impossible from a digit string;
                // negatives are a separate `Minus` token — so `is_finite` catches only overflow.)
                if !n.is_finite() {
                    return stop(
                        out,
                        ParseError::new(
                            "number literal is out of range for f64 (overflows to infinity)",
                            sl,
                            sc,
                        ),
                    );
                }
                Token::Number(n)
            } else {
                let Ok(n) = s.parse::<i64>() else {
                    return stop(
                        out,
                        ParseError::new(
                            format!("integer literal '{s}' is out of range for i64"),
                            sl,
                            sc,
                        ),
                    );
                };
                Token::Int(n)
            };
            out.push(Spanned {
                tok,
                line: sl,
                col: sc,
            });
            continue;
        }

        // identifier / keyword
        if c.is_alphabetic() || c == '_' {
            let mut s = String::new();
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                s.push(chars[i]);
                i += 1;
                col += 1;
            }
            // Identifiers are emitted RAW into every backend — the `.h`, the `.pas`, and the
            // `#[no_mangle]` Rust — so they must be ASCII for the same reason a string literal
            // must be, ninety lines above: a generated artifact that is not ASCII trips MSVC
            // C4819 under `/WX`. `emit.rs` already refuses a non-ASCII MODULE name; identifiers
            // were the hole between the two, and they are the ones that reach the header.
            //
            // Measured before this check: `export fn café(…)` compiled and then failed inside
            // GENERATED Rust with `#[no_mangle] requires ASCII identifier`, and
            // `export fn f(가격: f64)` built successfully and wrote a `.h` MSVC read as valid
            // under CP949 and rejected under CP1252 — a header whose meaning depends on the
            // reader's code page is worse than one that simply fails.
            if let Some(bad) = s.chars().find(|c| !c.is_ascii()) {
                return stop(
                    out,
                    ParseError::new(
                        format!(
                            "'{bad}' is not allowed in a name — identifiers must be ASCII \
                             letters, digits and `_`, because they are written unchanged into \
                             the generated C header and Delphi unit"
                        ),
                        sl,
                        sc,
                    ),
                );
            }
            let tok = match s.as_str() {
                "export" => Token::Export,
                "fn" => Token::Fn,
                "if" => Token::If,
                "else" => Token::Else,
                "return" => Token::Return,
                "true" => Token::True,
                "false" => Token::False,
                "error" => Token::Error,
                "fail" => Token::Fail,
                "try" => Token::Try,
                "let" => Token::Let,
                "mut" => Token::Mut,
                "out" => Token::Out,
                "while" => Token::While,
                "as" => Token::As,
                _ => Token::Ident(s),
            };
            out.push(Spanned {
                tok,
                line: sl,
                col: sc,
            });
            continue;
        }

        // `a & b` is the most likely typo now that `&&` exists, and "unexpected character"
        // is a poor answer to it. Mathless has no bitwise operators (SPEC-logical-ops DP-B1).
        //
        // The same reasoning covers the LANGUAGE gaps, and they were measured to need it:
        // writing twelve ordinary business rules in today's surface, all three that failed
        // failed on a character. `lines: f64[]` said "unexpected character '['" — a user is
        // told their bracket is wrong when what is missing is arrays. Naming the feature
        // costs one arm each and turns a puzzle into a known limit.
        let msg = match c {
            '&' => "`&` is not an operator in Mathless — did you mean `&&`?".to_string(),
            '|' => "`|` is not an operator in Mathless — did you mean `||`?".to_string(),
            // A `.` inside a number and the `..` of a range are consumed above, so one arriving
            // here is a field access (`c.tier`) or a stray dot.
            //
            // A dot followed by a digit is someone writing `.5`, not reaching for a field.
            // Reporting it as field access asserted the opposite of the input — the `.` here
            // IS meant to be part of a number literal, which is what the other arm's message
            // says is the only thing it can be.
            '.' if chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) => {
                "a number must start with a digit — write `0.5`, not `.5`".to_string()
            }
            // The method another language has. Not its other names: guessing at `add` would be
            // told to someone with a field of that name.
            '.' if chars[i + 1..].starts_with(&['p', 'u', 's', 'h']) => {
                "a list has no methods in Mathless — add an element to its end with \
                 `push(xs, value)`"
                    .to_string()
            }
            '.' if crate::typeck::is_sort(&word_at(&chars[i + 1..])) => {
                format!(
                    "a list has no methods in Mathless, and {}",
                    crate::typeck::sorting()
                )
            }
            '.' => "field access is not in Mathless yet — `.` is only part of a number literal"
                .to_string(),
            // One character, two features. Naming only the option type told the author of
            // `n > 1 ? 1 : 2` about a type they had not written.
            '?' => "`?` is not in Mathless — one of two values is chosen with \
                    `if c { a } else { b }`, and there is no option type"
                .to_string(),
            // Quoting the character is useless when it has no glyph — a non-breaking space
            // printed as a space, so the message showed the user exactly what their editor
            // already showed them. Name the codepoint instead.
            c if !c.is_ascii_graphic() => format!(
                "unexpected character U+{:04X} — it is invisible or non-printable, so it does \
                 not look wrong in an editor. A non-breaking space (U+00A0) pasted from a \
                 document is the usual cause; replace it with a plain space",
                c as u32
            ),
            _ => format!("unexpected character '{c}'"),
        };
        out.push(Spanned {
            tok: Token::Eof,
            line: sl,
            col: sc,
        });
        return (out, Some(ParseError::new(msg, sl, sc)));
    }

    out.push(Spanned {
        tok: Token::Eof,
        line,
        col,
    });
    (out, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Token> {
        tokenize(src).unwrap().into_iter().map(|s| s.tok).collect()
    }

    #[test]
    fn lexes_arrow_and_ops_not_greedily() {
        assert_eq!(
            toks("-> - >= > <= == != * /"),
            vec![
                Token::Arrow,
                Token::Minus,
                Token::Ge,
                Token::Gt,
                Token::Le,
                Token::EqEq,
                Token::Ne,
                Token::Star,
                Token::Slash,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn lexes_mut_as_a_keyword_not_an_identifier() {
        // WM1: `mut` modifies `let`; it must not fall through to `Token::Ident`.
        assert_eq!(
            toks("let mut x"),
            vec![
                Token::Let,
                Token::Mut,
                Token::Ident("x".to_string()),
                Token::Eof,
            ]
        );
        // Still a plain identifier when it only starts with the same letters.
        assert_eq!(
            toks("mutable"),
            vec![Token::Ident("mutable".to_string()), Token::Eof]
        );
    }

    #[test]
    fn lexes_while_as_a_keyword_not_an_identifier() {
        // WW1: `while` starts a loop statement; a name that merely begins with it does not.
        assert_eq!(
            toks("while b"),
            vec![Token::While, Token::Ident("b".to_string()), Token::Eof]
        );
        assert_eq!(
            toks("whilex"),
            vec![Token::Ident("whilex".to_string()), Token::Eof]
        );
    }

    #[test]
    fn lexes_keywords_idents_numbers_and_skips_comments() {
        assert_eq!(
            toks("// c\nexport fn x 0.9 12 true"),
            vec![
                Token::Export,
                Token::Fn,
                Token::Ident("x".into()),
                Token::Number(0.9),
                Token::Int(12),
                Token::True,
                Token::Eof,
            ]
        );
    }

    #[test]
    fn rejects_unexpected_char_with_position() {
        let e = tokenize("fn @").unwrap_err();
        assert!(e.message.contains('@'));
        assert_eq!((e.line, e.col), (1, 4));
    }

    #[test]
    fn rejects_a_float_literal_that_overflows_f64() {
        // A huge DECIMAL literal overflows f64 to `inf`; that must be a lex error, not a silent
        // `inf` that codegen would emit as invalid Rust (`inff64`). (A no-dot literal would be
        // an integer, so the `.0` is what routes this to the f64 path.)
        let e = tokenize(&format!("{}.0", "9".repeat(400))).unwrap_err();
        assert!(
            e.message.to_lowercase().contains("f64"),
            "message was: {}",
            e.message
        );
    }

    #[test]
    fn rejects_an_integer_literal_that_overflows_i64() {
        // A no-dot literal is an integer; one that exceeds i64 is a lex error.
        let e = tokenize(&"9".repeat(40)).unwrap_err();
        assert!(
            e.message.to_lowercase().contains("range"),
            "message was: {}",
            e.message
        );
    }
}
