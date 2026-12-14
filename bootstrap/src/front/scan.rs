use super::{grammar::Grammar, Error, Token, EBNF, RESERVED};

pub(super) fn class(s: &str) -> &'static str {
    match s {
        "<INDENT>" => "INDENT",
        "<DEDENT>" => "DEDENT",
        "<EOL>" => "EOL",
        _ if s.starts_with("\"\"\"") => "DOCSTRING",
        _ if s.starts_with('"') => "STRING",
        _ if s.starts_with('/') && s.len() > 1 => "PATH",
        _ if s.starts_with("0t") => "TRIT",
        _ if s.as_bytes()[0].is_ascii_digit() && s.contains('.') => "NUCLIDE",
        _ if s.bytes().all(|c| c.is_ascii_digit()) => "UINT",
        _ if s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            && !s.as_bytes()[0].is_ascii_digit()
            && !RESERVED.contains(&s) =>
        {
            "ID"
        }
        _ => "",
    }
}

struct Scan<'a> {
    rest: &'a str,
    line: usize,
    col: usize,
    depth: usize,
    line_start: usize,
    out: Vec<Token>,
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn clean_path(s: &str) -> bool {
    s.starts_with('/')
        && s[1..].split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part.bytes().all(|c| is_word(c) || matches!(c, b'-' | b'.'))
        })
}

// Return the byte count of one valid UTF-8 JSON string. Lone surrogates
// would not decode to Unicode scalar values.
fn string_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 1;
    loop {
        match b.get(i)? {
            b'"' => return Some(i + 1),
            b'\\' => {
                i += 1;
                match b.get(i)? {
                    b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => (),
                    b'u' => {
                        let unit = |idx| {
                            let raw = b.get(idx..idx + 4)?;
                            if !raw.iter().all(u8::is_ascii_hexdigit) {
                                return None;
                            }
                            u16::from_str_radix(std::str::from_utf8(raw).ok()?, 16).ok()
                        };
                        let u = unit(i + 1)?;
                        i += 4;
                        if (0xd800..=0xdbff).contains(&u) {
                            if b.get(i + 1..i + 3)? != b"\\u"
                                || !(0xdc00..=0xdfff).contains(&unit(i + 3)?)
                            {
                                return None;
                            }
                            i += 6;
                        } else if (0xdc00..=0xdfff).contains(&u) {
                            return None;
                        }
                    }
                    _ => return None,
                }
            }
            0..=31 => return None,
            _ => (),
        }
        i += 1;
    }
}

impl Scan<'_> {
    fn token(&mut self, s: &str) {
        self.out.push(Token {
            text: s.to_owned(),
            line: self.line,
            col: self.col,
        });
    }

    fn error(&self, code: usize) -> Error {
        Error::new("lex", code, self.line, self.col)
    }

    fn consume(&mut self, n: usize) {
        let part = &self.rest[..n];
        for ch in part.chars() {
            if ch == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
        }
        self.rest = &self.rest[n..];
    }

    fn indent(&mut self, depth: usize) -> Result<(), Error> {
        if depth > self.depth + 1 {
            return Err(self.error(206));
        }
        if self.depth < depth {
            self.token("<INDENT>");
        }
        for _ in depth..self.depth {
            self.token("<DEDENT>");
        }
        self.depth = depth;
        self.line_start = self.out.len();
        Ok(())
    }

    fn prev(&self, k: usize) -> &str {
        if k > self.out.len() - self.line_start {
            ""
        } else {
            &self.out[self.out.len() - k].text
        }
    }

    fn path_slot(&self) -> bool {
        matches!(
            self.prev(1),
            "map" | "tap" | "in" | "out" | "at" | "ctl" | "unspool" | "next" | "observe"
        ) || matches!(self.prev(2), "connect" | "to")
    }

    fn number(&self) -> Result<usize, Error> {
        let s = self.rest;
        if let Some(t) = s.strip_prefix("0t") {
            let n = t
                .bytes()
                .take_while(|b| matches!(b, b'0' | b'+' | b'-'))
                .count();
            if n == 0 || t.as_bytes().get(n).is_some_and(|b| is_word(*b)) {
                return Err(self.error(201));
            }
            return Ok(2 + n);
        }
        if s.starts_with("0_") {
            let n = s.bytes().take_while(|b| is_word(*b)).count();
            if !matches!(&s[..n], "0_D" | "0_H" | "0_sym") {
                return Err(self.error(201));
            }
            return Ok(n);
        }
        let mut n = s.bytes().take_while(u8::is_ascii_digit).count();
        if n > 1 && s.starts_with('0') {
            return Err(self.error(201));
        }
        if s[n..].starts_with('.') && s.as_bytes().get(n + 1).is_some_and(u8::is_ascii_digit) {
            let decl = self.prev(1) == "=" && self.prev(3) == "nuclide";
            if !decl && !matches!(self.prev(1), "==" | "!=") {
                return Err(self.error(201));
            }
            n += 1;
            n += s[n..].bytes().take_while(u8::is_ascii_digit).count();
        }
        if s.as_bytes().get(n).is_some_and(|c| is_word(*c)) {
            return Err(self.error(201));
        }
        Ok(n)
    }

    fn length(&self, ops: &[&str]) -> Result<usize, Error> {
        let s = self.rest;
        let b = s.as_bytes()[0];
        if let Some(doc) = s.strip_prefix("\"\"\"") {
            return doc
                .find("\"\"\"")
                .map(|n| n + 6)
                .ok_or_else(|| self.error(206));
        }
        if b == b'"' {
            return string_len(s).ok_or_else(|| self.error(206));
        }
        if b == b'\t' || (b == b'#' && s[1..].chars().next().is_none_or(char::is_whitespace)) {
            return Err(self.error(206));
        }
        if self.path_slot() && (b == b'/' || s.starts_with("./") || s.starts_with("../")) {
            let len = s
                .bytes()
                .take_while(|b| !b.is_ascii_whitespace() && !matches!(b, b',' | b')' | b'=' | b':'))
                .count();
            return if clean_path(&s[..len]) {
                Ok(len)
            } else {
                Err(self.error(202))
            };
        }
        if s.starts_with("//") {
            return Err(self.error(206));
        }
        if s.starts_with(":=") {
            return Err(self.error(202));
        }
        if s.starts_with("aod::sys") && s.as_bytes().get(8).is_none_or(|c| !is_word(*c)) {
            return Err(Error::new("check", 301, self.line, self.col));
        }
        if s.starts_with('.') && s.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
            return Err(self.error(201));
        }
        if b.is_ascii_digit() {
            return self.number();
        }
        if is_word(b) {
            return Ok(s.bytes().take_while(|c| is_word(*c)).count());
        }
        if matches!(b, b'?' | b'[') {
            return Ok(1);
        }
        ops.iter()
            .find(|op| s.starts_with(**op))
            .map(|op| op.len())
            .ok_or_else(|| self.error(206))
    }
}

pub fn lex(src: &str) -> Result<Vec<Token>, Error> {
    let g = Grammar::read(EBNF);
    let mut s = Scan {
        rest: src.strip_prefix('\u{feff}').unwrap_or(src),
        line: 1,
        col: 1,
        depth: 0,
        line_start: 0,
        out: Vec::new(),
    };
    let mut bol = true;
    while !s.rest.is_empty() {
        let spaces = s.rest.bytes().take_while(|b| *b == b' ').count();
        s.consume(spaces);
        if s.rest.is_empty() {
            break;
        }
        if s.rest.starts_with('\n') || s.rest.starts_with("\r\n") {
            if !bol {
                s.token("<EOL>");
            }
            s.consume(if s.rest.starts_with('\r') { 2 } else { 1 });
            bol = true;
            continue;
        }
        if bol {
            if spaces % 4 != 0 {
                return Err(s.error(206));
            }
            s.indent(spaces / 4)?;
            bol = false;
        }
        let len = s.length(&g.ops)?;
        s.token(&s.rest[..len]);
        s.consume(len);
    }
    if !bol {
        s.token("<EOL>");
    }
    s.indent(0)?;
    Ok(s.out)
}

// These forbidden syntactic forms often have no EBNF production. Classify
// them before fallback syntax diagnostics. Value flow is checked on the AST.
pub(super) fn guard(tokens: &[Token]) -> Result<(), Error> {
    let mut substrate = "";
    let mut block = "";
    for line in tokens.split(|t| t.text == "<EOL>") {
        let Some(i) = line
            .iter()
            .position(|t| !matches!(&*t.text, "<INDENT>" | "<DEDENT>"))
        else {
            continue;
        };
        let row = &line[i..];
        let word = |p: usize| row.get(p).map_or("", |t| t.text.as_str());
        if row[0].col == 1 {
            block = word(0);
            if block == "substrate" {
                substrate = word(1);
            }
            if block == "wiring" && substrate != "host" {
                return Err(row[0].fail("check", 301));
            }
        }
        for (j, tok) in row.iter().enumerate() {
            let w = tok.text.as_str();
            let next = word(j + 1);
            if w == "var" {
                return Err(tok.fail("lex", 202));
            }
            if matches!(w, "if" | "for" | "else" | "loop" | "select" | "while" | "?") {
                return Err(tok.fail("parse", 203));
            }
            if w == "["
                || (w == "packet" && next == "<")
                || (matches!(w, "concat" | "slice" | "set_at") && next == "(")
                || (w == "at" && next == "coord")
                || (w == "row" && next.starts_with('"'))
            {
                return Err(tok.fail("parse", 204));
            }
            if (matches!(word(0), "flow" | "boundaries") && matches!(w, "<->" | "↔"))
                || (j == 0 && matches!(w, "mount" | "ctl") && block != "wiring")
            {
                return Err(tok.fail("parse", 205));
            }
            if w == "\"aod::sys\""
                || w.starts_with("\"aod::sys:")
                || (w == "/ctl" && substrate != "host")
            {
                return Err(tok.fail("check", 301));
            }
            if (block == "view" || substrate == "surface")
                && matches!(w, "=>" | "⇒")
                && matches!(next, "next" | "closure" | "beat")
            {
                return Err(row[j + 1].fail("verify", 304));
            }
        }
    }
    Ok(())
}
