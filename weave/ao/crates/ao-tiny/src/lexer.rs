//! Native a|Omega 2.0 lexer supporting Unicode + 1:1 ASCII aliases.
//!
//! Enforces parse-time fail-closed bans on float literals, Von Neumann control
//! constructs, positional keywords, and host representation leaks above BETWEEN.

use crate::error::{AoError, ErrorCode, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Doc(String),
    Ident(String),
    Int(i64),
    // Layer-0 native boundary symbols
    Null,       // Null / null
    ZeroH,      // 0_H
    ZeroD,      // 0_D
    PosEps,     // ε / +eps
    NegEps,     // -ε / -eps
    Turnstile,  // ⊢ / |-
    BiArrow,    // ↔ / <->
    Squiggle,   // ⇝ / ~>
    FoldUp,     // Fold↑ / Fold^
    ExposeDown, // Expose↓ / Expose_
    SelfKw,     // SELF
    BetweenKw,  // BETWEEN
    NotSelfKw,  // NOT-SELF
    // Layer-1+ read-only observer sigils & operators
    Query,      // ?
    Audit,      // !
    JoinB,      // ⋈_B / ><_B
    FatArrow,   // =>
    LeftArrow,  // <=
    // Punctuation
    LParen,     // (
    RParen,     // )
    LBracket,   // [
    RBracket,   // ]
    LBrace,     // {
    RBrace,     // }
    Pipe,       // |
    Comma,      // ,
    Semi,       // ;
    Colon,      // :
    Eq,         // =
    At,         // @
    MountPath(String), // Plan 9 / Inferno mount path `/ctl`, `/between/inject`, etc.
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

const BANNED_CONTROL_WORDS: &[&str] = &[
    "rule", "yield", "let", "if", "else", "for", "while", "loop", "fn", "def", "func",
];

const BANNED_POSITIONAL_WORDS: &[&str] = &["arg", "at_word", "stride"];

const BANNED_SYSCALL_WORDS: &[&str] = &[
    "aod_sys",
    "syscall",
    "sys_write",
    "sys_read",
    "sys_open",
    "sys_mmap",
    "raw_fd",
];

/// Lexical guardrails against host-machine representation leaks above BETWEEN
/// (D2/G5), supplemented by representation-blind typed IR enforcement in `afc-core`
/// and `ao-tiny::firewall`.
const BANNED_REPR_LEAK_WORDS: &[&str] = &[
    "byte_offset",
    "offsetof",
    "lane_width",
    "lane_count",
    "lanes_31",
    "lanes_32",
    "pack_u64",
    "raw_bytes",
    "bit_offset",
    "cell_bytes_64",
    "opcode",
    "emit_x86",
    "posix_fd",
    "sizeof",
    "alignof",
    "f32",
    "f64",
];

fn normalize_unicode_ident(raw: &str) -> String {
    match raw {
        "Δbip" => "delta_bip".to_string(),
        "δ_3" => "delta_3".to_string(),
        "ρ^D" => "rho_D".to_string(),
        "ρ_ω^D" => "rho_w_D".to_string(),
        "Q^D" => "Q_D".to_string(),
        "Φ^D" => "Phi_D".to_string(),
        "J^D" => "J_D".to_string(),
        "Λ" => "Lambda".to_string(),
        "T_k^×" => "T_k^x".to_string(),
        "C_{ij,k}^×" => "C_x".to_string(),
        other => other.to_string(),
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_' || matches!(ch, 'Δ' | 'δ' | 'ρ' | 'Φ' | 'Λ' | 'ω')
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_alphanumeric()
        || matches!(
            ch,
            '_' | '^' | '×' | 'ω' | '↑' | '↓' | '+'
        )
}

pub fn lex(src: &str) -> Result<Vec<Token>, AoError> {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut out = Vec::new();

    while i < n {
        let ch = chars[i];
        let span = Span::new(line, col);

        // Whitespace
        if ch.is_whitespace() {
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
            i += 1;
            continue;
        }

        // Line comment `# ...`
        if ch == '#' {
            while i < n && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        // Passive docstring `""" ... """`
        if ch == '"' && i + 2 < n && chars[i + 1] == '"' && chars[i + 2] == '"' {
            i += 3;
            col += 3;
            let mut body = String::new();
            let mut closed = false;
            while i < n {
                if chars[i] == '"' && i + 2 < n && chars[i + 1] == '"' && chars[i + 2] == '"' {
                    i += 3;
                    col += 3;
                    closed = true;
                    break;
                }
                let c = chars[i];
                body.push(c);
                if c == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                i += 1;
            }
            if !closed {
                return Err(AoError::new(
                    "lex",
                    ErrorCode::UnclosedDelimiter,
                    span,
                    "unterminated passive docstring \"\"\"",
                ));
            }
            out.push(Token {
                kind: TokenKind::Doc(body),
                span,
            });
            continue;
        }

        // Unicode multi-char or single-char operators
        if ch == '⊢' {
            out.push(Token {
                kind: TokenKind::Turnstile,
                span,
            });
            i += 1;
            col += 1;
            continue;
        }
        if ch == '↔' {
            out.push(Token {
                kind: TokenKind::BiArrow,
                span,
            });
            i += 1;
            col += 1;
            continue;
        }
        if ch == '⇝' {
            out.push(Token {
                kind: TokenKind::Squiggle,
                span,
            });
            i += 1;
            col += 1;
            continue;
        }
        if ch == 'ε' {
            out.push(Token {
                kind: TokenKind::PosEps,
                span,
            });
            i += 1;
            col += 1;
            continue;
        }
        if ch == '⋈' {
            if i + 2 < n && chars[i + 1] == '_' && chars[i + 2] == 'B' {
                out.push(Token {
                    kind: TokenKind::JoinB,
                    span,
                });
                i += 3;
                col += 3;
                continue;
            }
            return Err(AoError::new(
                "lex",
                ErrorCode::UnknownSymbol,
                span,
                "expected ⋈_B",
            ));
        }

        // ASCII multi-char aliases
        if ch == '>' && i + 3 < n && chars[i + 1] == '<' && chars[i + 2] == '_' && chars[i + 3] == 'B'
        {
            out.push(Token {
                kind: TokenKind::JoinB,
                span,
            });
            i += 4;
            col += 4;
            continue;
        }
        if ch == '<' && i + 2 < n && chars[i + 1] == '-' && chars[i + 2] == '>' {
            out.push(Token {
                kind: TokenKind::BiArrow,
                span,
            });
            i += 3;
            col += 3;
            continue;
        }
        if ch == '<' && i + 1 < n && chars[i + 1] == '=' {
            out.push(Token {
                kind: TokenKind::LeftArrow,
                span,
            });
            i += 2;
            col += 2;
            continue;
        }
        if ch == '=' && i + 1 < n && chars[i + 1] == '>' {
            out.push(Token {
                kind: TokenKind::FatArrow,
                span,
            });
            i += 2;
            col += 2;
            continue;
        }
        if ch == '|' && i + 1 < n && chars[i + 1] == '-' {
            out.push(Token {
                kind: TokenKind::Turnstile,
                span,
            });
            i += 2;
            col += 2;
            continue;
        }
        if ch == '~' && i + 1 < n && chars[i + 1] == '>' {
            out.push(Token {
                kind: TokenKind::Squiggle,
                span,
            });
            i += 2;
            col += 2;
            continue;
        }

        // `+eps` or signed positive integer `+1`
        if ch == '+' {
            if i + 3 < n
                && chars[i + 1] == 'e'
                && chars[i + 2] == 'p'
                && chars[i + 3] == 's'
                && (i + 4 == n || !is_ident_continue(chars[i + 4]))
            {
                out.push(Token {
                    kind: TokenKind::PosEps,
                    span,
                });
                i += 4;
                col += 4;
                continue;
            }
            if i + 1 < n && chars[i + 1].is_ascii_digit() {
                i += 1;
                col += 1;
                let (val, new_i, new_col) = lex_number(&chars, i, col, span, 1)?;
                i = new_i;
                col = new_col;
                out.push(Token {
                    kind: TokenKind::Int(val),
                    span,
                });
                continue;
            }
            return Err(AoError::new(
                "lex",
                ErrorCode::UnknownSymbol,
                span,
                "unexpected '+' token",
            ));
        }

        // `-ε`, `-eps`, or negative integer `-1`
        if ch == '-' {
            if i + 1 < n && chars[i + 1] == 'ε' {
                out.push(Token {
                    kind: TokenKind::NegEps,
                    span,
                });
                i += 2;
                col += 2;
                continue;
            }
            if i + 3 < n
                && chars[i + 1] == 'e'
                && chars[i + 2] == 'p'
                && chars[i + 3] == 's'
                && (i + 4 == n || !is_ident_continue(chars[i + 4]))
            {
                out.push(Token {
                    kind: TokenKind::NegEps,
                    span,
                });
                i += 4;
                col += 4;
                continue;
            }
            if i + 1 < n && chars[i + 1].is_ascii_digit() {
                i += 1;
                col += 1;
                let (val, new_i, new_col) = lex_number(&chars, i, col, span, -1)?;
                i = new_i;
                col = new_col;
                out.push(Token {
                    kind: TokenKind::Int(val),
                    span,
                });
                continue;
            }
            return Err(AoError::new(
                "lex",
                ErrorCode::UnknownSymbol,
                span,
                "unexpected '-' token",
            ));
        }

        // `0_H`, `0_D`, or integer literal (with strict float ban!)
        if ch.is_ascii_digit() {
            if ch == '0' && i + 2 < n && chars[i + 1] == '_' && chars[i + 2] == 'H' {
                out.push(Token {
                    kind: TokenKind::ZeroH,
                    span,
                });
                i += 3;
                col += 3;
                continue;
            }
            if ch == '0' && i + 2 < n && chars[i + 1] == '_' && chars[i + 2] == 'D' {
                out.push(Token {
                    kind: TokenKind::ZeroD,
                    span,
                });
                i += 3;
                col += 3;
                continue;
            }
            let (val, new_i, new_col) = lex_number(&chars, i, col, span, 1)?;
            i = new_i;
            col = new_col;
            out.push(Token {
                kind: TokenKind::Int(val),
                span,
            });
            continue;
        }

        // Plan 9 / Inferno mount path `/ctl`, `/between/inject`, `/observe/live`, etc.
        if ch == '/' && i + 1 < n && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
            let start = i;
            i += 1;
            col += 1;
            while i < n
                && (chars[i].is_ascii_alphanumeric()
                    || matches!(chars[i], '_' | '/' | '-' | '.'))
            {
                i += 1;
                col += 1;
            }
            let path: String = chars[start..i].iter().collect();
            if path.contains("..") {
                return Err(AoError::new(
                    "lex",
                    ErrorCode::AmbientHostSyscallForbidden,
                    span,
                    format!("path traversal '{}' is forbidden in Plan 9 namespace", path),
                ));
            }
            out.push(Token {
                kind: TokenKind::MountPath(path),
                span,
            });
            continue;
        }

        // Single-character punctuation
        let punct = match ch {
            '?' => Some(TokenKind::Query),
            '!' => Some(TokenKind::Audit),
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            '|' => Some(TokenKind::Pipe),
            ',' => Some(TokenKind::Comma),
            ';' => Some(TokenKind::Semi),
            ':' => Some(TokenKind::Colon),
            '=' => Some(TokenKind::Eq),
            '@' => Some(TokenKind::At),
            _ => None,
        };
        if let Some(kind) = punct {
            out.push(Token { kind, span });
            i += 1;
            col += 1;
            continue;
        }

        // Identifiers, keywords, NOT-SELF, Fold↑/Fold^, Expose↓/Expose_, Unicode observer symbols
        if is_ident_start(ch) {
            let start = i;
            i += 1;
            col += 1;
            while i < n {
                let c = chars[i];
                // Catch `aod::sys` ambient host syscall namespace immediately (0 aod::sys)
                if c == ':'
                    && i + 4 < n
                    && chars[i + 1] == ':'
                    && &chars[start..i] == ['a', 'o', 'd']
                    && &chars[i + 2..i + 5] == ['s', 'y', 's']
                {
                    return Err(AoError::new(
                        "lex",
                        ErrorCode::AmbientHostSyscallForbidden,
                        span,
                        "ambient host syscall namespace 'aod::sys' is strictly forbidden (0 aod::sys; use Plan 9 /path mounts)",
                    ));
                }
                // Allow `NOT-SELF` hyphenated keyword
                if c == '-'
                    && i + 4 < n
                    && &chars[start..i] == ['N', 'O', 'T']
                    && &chars[i + 1..i + 5] == ['S', 'E', 'L', 'F']
                {
                    i += 5;
                    col += 5;
                    break;
                }
                // Allow `S_k^+` trailing `+` only right after `^`
                if c == '+' && i > start && chars[i - 1] == '^' {
                    i += 1;
                    col += 1;
                    continue;
                }
                if c == '+' {
                    break;
                }
                if is_ident_continue(c) {
                    i += 1;
                    col += 1;
                } else {
                    break;
                }
            }
            let raw: String = chars[start..i].iter().collect();

            // Check strict firewall bans before emitting token
            if BANNED_CONTROL_WORDS.contains(&raw.as_str()) {
                return Err(AoError::new(
                    "lex",
                    ErrorCode::ControlConstructForbidden,
                    span,
                    format!("imperative construct '{}' is forbidden in functionless a|Omega 2.0", raw),
                ));
            }
            if BANNED_POSITIONAL_WORDS.contains(&raw.as_str()) {
                return Err(AoError::new(
                    "lex",
                    ErrorCode::PositionalAccessForbidden,
                    span,
                    format!("positional accessor '{}' is forbidden (D3)", raw),
                ));
            }
            if BANNED_SYSCALL_WORDS.contains(&raw.as_str()) {
                return Err(AoError::new(
                    "lex",
                    ErrorCode::AmbientHostSyscallForbidden,
                    span,
                    format!("ambient host syscall token '{}' is forbidden (0 aod::sys)", raw),
                ));
            }
            if BANNED_REPR_LEAK_WORDS.contains(&raw.as_str()) {
                let code = if raw == "f32" || raw == "f64" {
                    ErrorCode::FloatForbidden
                } else {
                    ErrorCode::RepresentationLeakD2G5
                };
                return Err(AoError::new(
                    "lex",
                    code,
                    span,
                    format!("representation/float token '{}' is forbidden above BETWEEN (D2/G5)", raw),
                ));
            }

            let kind = match raw.as_str() {
                "Null" | "null" => TokenKind::Null,
                "SELF" => TokenKind::SelfKw,
                "BETWEEN" => TokenKind::BetweenKw,
                "NOT-SELF" => TokenKind::NotSelfKw,
                "Fold↑" | "Fold^" => TokenKind::FoldUp,
                "Expose↓" | "Expose_" => TokenKind::ExposeDown,
                _ => TokenKind::Ident(normalize_unicode_ident(&raw)),
            };
            out.push(Token { kind, span });
            continue;
        }

        return Err(AoError::new(
            "lex",
            ErrorCode::UnknownSymbol,
            span,
            format!("unexpected character '{}'", ch),
        ));
    }

    out.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(line, col),
    });
    Ok(out)
}

fn lex_number(
    chars: &[char],
    mut i: usize,
    mut col: usize,
    span: Span,
    sign: i64,
) -> Result<(i64, usize, usize), AoError> {
    let start = i;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
        col += 1;
    }
    // Reject float literals like `1.25` or `1e-3` or `2E5`
    if i < chars.len() && chars[i] == '.' {
        return Err(AoError::new(
            "lex",
            ErrorCode::FloatForbidden,
            span,
            "floating-point literals are strictly forbidden",
        ));
    }
    if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
        return Err(AoError::new(
            "lex",
            ErrorCode::FloatForbidden,
            span,
            "scientific-notation float literals are strictly forbidden",
        ));
    }
    let digits: String = chars[start..i].iter().collect();
    let parsed: i64 = digits.parse().map_err(|_| {
        AoError::new(
            "lex",
            ErrorCode::SyntaxError,
            span,
            format!("integer literal out of range: {}", digits),
        )
    })?;
    Ok((parsed.saturating_mul(sign), i, col))
}
