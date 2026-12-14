//! Lower a checked module into a dense, address-free data flow graph.
//! Rule bodies are specialized at call sites. Binders refer to SSA values,
//! so renaming a declaration leaves its value and owner unchanged.
use crate::{
    engine::{Code, Code::*, Op, State, LIMIT},
    front::{Node, Token},
    Error,
};
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, Error>;
type Env = BTreeMap<String, u32>;
#[derive(Clone, Default)]
pub struct Program {
    pub ops: Vec<Op>,
    pub locations: Vec<Error>,
    pub stream: bool,
    pub params: bool,
    pub journal: String,
}
impl Program {
    pub fn execute(&self, mode: u64, input: &[u8]) -> Result<Vec<u8>> {
        // All-zero is a valid initial State. Allocate directly on the heap to
        // keep the dispatcher's stack independent of its register capacity.
        let mut s = unsafe {
            let ptr = std::alloc::alloc_zeroed(std::alloc::Layout::new::<State>()) as *mut State;
            if ptr.is_null() {
                return Err(Error::new("arena", 305, 1, 1));
            }
            Box::from_raw(ptr)
        };
        s.size = input.len().min(s.input.len());
        s.input[..s.size].copy_from_slice(&input[..s.size]);
        for (i, op) in self.ops.iter().enumerate() {
            if s.apply(op, mode).is_none() {
                return Err(self.locations[i].clone());
            }
        }
        Ok(s.output[..s.used].to_vec())
    }
}
fn children<'a>(n: &'a Node, k: &'static str) -> impl Iterator<Item = &'a Node> {
    n.children.iter().filter(move |c| c.name == k)
}
fn one<'a>(n: &'a Node, k: &'static str) -> Option<&'a Node> {
    children(n, k).next()
}
pub fn docs(t: &[Token]) -> Vec<String> {
    t.iter()
        .filter(|x| x.text.starts_with("\"\"\""))
        .map(|x| x.text.trim_matches('"').trim().into())
        .collect()
}
pub fn journal(t: &[Token]) -> String {
    let mut span = Vec::new();
    let mut skip = false;
    for x in t {
        if skip && x.text == "<EOL>" {
            skip = false;
            continue;
        }
        skip = x.text.starts_with("\"\"\"");
        if skip {
            continue;
        }
        span.extend_from_slice(&(x.text.len() as u32).to_le_bytes());
        span.extend_from_slice(x.text.as_bytes());
    }
    crate::hash::digest(&span)
}
struct Builder<'a> {
    t: &'a [Token],
    rules: BTreeMap<String, &'a Node>,
    p: Program,
    depth: usize,
    guard: u32,
    window: i64,
    bindings: String,
    constants: BTreeMap<String, i64>,
}
impl<'a> Builder<'a> {
    fn fail(&self, at: usize) -> Error {
        let t = &self.t[at];
        Error::new("verify", 621, t.line, t.col)
    }
    fn word(&self, i: usize) -> &'a str {
        self.t[i].text.as_str()
    }
    fn push(&mut self, code: Code, args: &[u32], imm: i64, label: &str, at: usize) -> Result<u32> {
        let dst = self.p.ops.len() + 1;
        if dst >= LIMIT || args.len() > 8 || label.len() > 96 {
            return Err(self.fail(at));
        }
        let mut op = Op {
            code,
            dst: dst as u32,
            args: [0; 8],
            imm,
            count: args.len() as u16,
            guard: self.guard as u16,
            label_len: label.len() as u32,
            label: [0; 96],
        };
        op.args[..args.len()].copy_from_slice(args);
        op.label[..label.len()].copy_from_slice(label.as_bytes());
        self.p.ops.push(op);
        self.p.locations.push(self.fail(at));
        Ok(dst as u32)
    }
    fn num(&mut self, v: i64) -> Result<u32> {
        self.push(Integer, &[], v, "", 0)
    }
    fn cell(&mut self, data: [i64; 5]) -> Result<u32> {
        let mut regs = [0; 5];
        for (i, n) in data.iter().enumerate() {
            regs[i] = self.num(*n)?
        }
        self.push(Word, &regs, 0, "", 0)
    }
    fn leaf(&mut self, at: usize, env: &Env) -> Result<u32> {
        let w = self.word(at);
        if let Some(v) = env.get(w) {
            return Ok(*v);
        }
        if let Some(v) = self.constants.get(w) {
            return self.num(*v);
        }
        if let Ok(v) = w.parse() {
            return self.num(v);
        }
        if let Some(trits) = w.strip_prefix("0t") {
            return self.push(Trits, &[], 0, trits, at);
        }
        if w.split_once('.')
            .is_some_and(|(z, n)| z.parse::<u32>().is_ok() && n.parse::<u32>().is_ok())
        {
            return self.push(Text, &[], 0, w, at);
        }
        if w.starts_with('"') {
            return self.push(Text, &[], 0, w.trim_matches('"'), at);
        }
        match w {
            "0_D" | "0_sym" => self.num(0),
            "0_H" => self.push(Trits, &[], 0, "H", at),
            "pass0" | "⊙" => self.push(Trits, &[], 0, "+", at),
            "flip0H" | "↺" => self.push(Trits, &[], 0, "-", at),
            "SELF" => self.num(1),
            _ if w.starts_with('e') && w[1..].parse::<i64>().is_ok() => {
                self.num(w[1..].parse().unwrap())
            }
            _ => Err(self.fail(at)),
        }
    }
    fn expr(&mut self, mut n: &Node, env: &Env) -> Result<u32> {
        while n.children.len() == 1
            && (self.word(n.start) == "("
                || (n.start == n.children[0].start && n.end == n.children[0].end))
        {
            n = &n.children[0];
        }
        let at = n.start;
        let kids = &n.children;
        let op = self.word(at);
        if n.end == at + 1 {
            return self.leaf(at, env);
        }
        match n.name.as_str() {
            "primary_expr" if op == "(" => return self.expr(&kids[0], env),
            "primary_expr" if self.word(at + 1) == "(" => {
                let mut args = Vec::new();
                if let Some(list) = one(n, "expr_list") {
                    for item in children(list, "expr") {
                        args.push(self.expr(item, env)?)
                    }
                }
                return self.call(op, &args, at);
            }
            "branch_triple" => {
                let mut a = Vec::new();
                for item in children(n, "expr") {
                    a.push(self.expr(item, env)?)
                }
                return self.push(Triple, &a, 0, "", at);
            }
            "unary_expr" if kids.len() == 2 => {
                let a = self.expr(&kids[1], env)?;
                let code = match op {
                    "∂" | "@d" => Boundary,
                    "#" => Cells,
                    "-" => Neg,
                    "sum" | "∑" => Total,
                    _ => return Err(self.fail(at)),
                };
                return self.push(code, &[a], 0, "", at);
            }
            "not_pred" if op == "not" || op == "¬" => {
                let v = self.expr(&kids[0], env)?;
                return self.push(Not, &[v], 0, "", at);
            }
            "postfix_expr" => {
                let mut v = self.expr(&kids[0], env)?;
                for k in &kids[1..] {
                    let w = self.word(k.end - 1);
                    let code = match w {
                        "cells" => Cells,
                        "n_plus" => PlusCount,
                        "n_minus" => MinusCount,
                        "n_open" => OpenCount,
                        "grade" => Grade,
                        "lineages" => Lines,
                        "vkick" | "↓" | "↑" | "^kick" => Turn,
                        _ => return Err(self.fail(k.start)),
                    };
                    v = self.push(code, &[v], 0, "", k.start)?;
                }
                return Ok(v);
            }
            _ => (),
        }
        if kids.len() == 1 {
            let v = self.expr(&kids[0], env)?;
            if n.name == "group_expr" && kids[0].end < n.end {
                return self.push(Turn, &[v], 0, "", kids[0].end);
            }
            return Ok(v);
        }
        if kids.is_empty() {
            return Err(self.fail(at));
        }
        let mut v = self.expr(&kids[0], env)?;
        let mut pos = kids[0].end;
        for k in &kids[1..] {
            if k.name.ends_with("_op") {
                continue;
            }
            let b = self.expr(k, env)?;
            let code = match self.word(pos) {
                "+" | ".+" | "⊕" | "@+" => Plus,
                "-" | ".-" => Minus,
                "*" | ".*" | "dot" | "⋅" => {
                    if self.p.ops[b as usize - 1].code == Log {
                        Symbolic
                    } else {
                        Times
                    }
                }
                "/" | "./" | "div" | "÷" => Over,
                "%" => Modulo,
                "^" => Power,
                "==" | "≡" | "===_dig" => Eq,
                "!=" => Ne,
                "<" => Lt,
                ">" => Gt,
                ">=" => Ge,
                "<=" => Le,
                "and" | "∧" => And,
                "or" | "∨" => Or,
                "⊢" | "|-" => Address,
                "\\" | "∖" => Overlay,
                "|" | "++" | "∥" | "||" | ":" | "∶" | ";" | "~" | "===" | "--" | "—" | ".." => {
                    Join
                }
                "><" | "⋈" => Times,
                _ => return Err(self.fail(pos)),
            };
            v = self.push(code, &[v, b], 0, "", pos)?;
            pos = k.end;
        }
        if pos < n.end && matches!(self.word(pos), "yro" | ":ring") {
            v = self.push(Turn, &[v], 0, "", pos)?
        }
        Ok(v)
    }
    fn call(&mut self, name: &str, args: &[u32], at: usize) -> Result<u32> {
        if let Some(&rule) = self.rules.get(name) {
            if self.depth >= 32 {
                return Err(Error::new("verify", 303, self.t[at].line, self.t[at].col));
            }
            let mut env = Env::new();
            if let Some(params) = one(rule, "param_list") {
                for (i, p) in children(params, "param_item").enumerate() {
                    env.insert(
                        self.word(p.start).into(),
                        *args.get(i).ok_or_else(|| self.fail(at))?,
                    );
                }
            }
            if env.len() != args.len() {
                return Err(self.fail(at));
            }
            self.depth += 1;
            let ret = self.body(one(rule, "rule_body").unwrap(), &mut env);
            self.depth -= 1;
            return ret;
        }
        let arity = match name {
            "cell" => Some(5),
            "at_word" | "min" | "max" | "arg" | "delta_3" => Some(2),
            "log" | "abs" | "bare_vertex" | "window_row" | "lanes" => Some(1),
            "cell_abi" | "reference_windows" => Some(0),
            "window_counts" => Some(6),
            _ => None,
        };
        if arity.is_some_and(|n| args.len() != n) {
            return Err(self.fail(at));
        }
        let code = match name {
            "cell" => Word,
            "at_word" => Field,
            "min" => Min,
            "max" => Max,
            "abs" => Abs,
            "log" => Log,
            "arg" if args.len() == 2 => {
                self.p.params = true;
                let index = &self.p.ops[args[0] as usize - 1];
                if index.code != Integer || !(0..96).contains(&index.imm) {
                    return Err(self.fail(at));
                }
                let ix = index.imm;
                return self.push(Arg, &args[1..], ix, "", at);
            }
            "bare_vertex" if args.len() == 1 => {
                // Reconstruct transition histograms for each arrival direction.
                // Collapsing the direction is invalid if the next vertices
                // have distinct conditional counts, even at a shared endpoint.
                let arg = &self.p.ops[args[0] as usize - 1];
                if arg.code != Trits || arg.label().len() != 4 {
                    return Err(self.fail(at));
                }
                let mut vertex = 0;
                for digit in arg.label() {
                    vertex = 2 * vertex
                        + match digit {
                            b'0' => 0,
                            b'+' => 1,
                            _ => return Err(self.fail(at)),
                        }
                }
                let mut law = [[0; 16]; 4];
                for (arrival, row) in law.iter_mut().enumerate() {
                    for edge in 0..4 {
                        if edge != arrival {
                            row[vertex ^ (1 << edge)] += 1;
                        }
                    }
                }
                if law[1..].iter().any(|row| *row != law[0]) {
                    return Err(Error::new("markov", 617, self.t[at].line, self.t[at].col));
                }
                return self.num(vertex as i64);
            }
            _ if self.constants.contains_key(name) => Tuple,
            _ => {
                let id = match name {
                    "q4" => 1,
                    "stokes" => 2,
                    "window_counts" => 3,
                    "reference_windows" => 4,
                    "dimer" => 5,
                    "lanes" => 6,
                    "window_row" => 7,
                    "cell_abi" => 8,
                    "delta_3" => 9,
                    _ => return Err(self.fail(at)),
                };
                return self.push(Row, args, id, "", at);
            }
        };
        self.push(code, args, 0, "", at)
    }
    fn body(&mut self, n: &Node, env: &mut Env) -> Result<u32> {
        for a in children(n, "let_stmt") {
            let v = self.expr(one(a, "expr").unwrap(), env)?;
            let v = self.push(Place, &[v], 0, "", a.start)?;
            env.insert(self.word(a.start + 1).into(), v);
        }
        let v = self.expr(one(n, "expr").unwrap(), env)?;
        // Only the selected resonance arm may evaluate partial operators.
        // Guard slots are ordinary SSA results shared by all projections.
        let outer = self.guard;
        let mut arms = Vec::new();
        for a in children(n, "res_arm") {
            let p = one(a, "res_pat").unwrap();
            let mut nested = env.clone();
            let token = self.word(p.start);
            let test = if token.starts_with('"')
                || token.as_bytes()[0].is_ascii_digit()
                || self.constants.contains_key(token)
            {
                let b = self.leaf(p.start, env)?;
                Some(self.push(Is, &[v, b], 0, "", p.start)?)
            } else {
                nested.insert(token.into(), v);
                None
            };
            let remaining = if let Some(hit) = test {
                let missing = self.push(Not, &[hit], 0, "", p.start)?;
                self.guard = hit;
                missing
            } else {
                0
            };
            let val = if let Some(e) = one(a, "expr") {
                self.expr(e, &nested)?
            } else {
                self.body(one(a, "rule_body").unwrap(), &mut nested)?
            };
            arms.push((test, val));
            self.guard = remaining;
            if test.is_none() {
                break;
            }
        }
        self.guard = outer;
        if arms.is_empty() {
            return Ok(v);
        }
        let mut ret = self.num(0)?;
        for (test, val) in arms.into_iter().rev() {
            ret = if let Some(test) = test {
                self.push(Choose, &[test, val, ret], 0, "", n.start)?
            } else {
                val
            };
        }
        Ok(ret)
    }

    fn report(&mut self, name: &str, v: u32, at: usize) -> Result<()> {
        self.push(Print, &[v], 0, name, at)?;
        Ok(())
    }
    // The harness is data, separate from module recognition and executable code.
    fn sample(&self, name: &str, at: usize) -> Result<Option<Vec<i64>>> {
        for line in self.bindings.lines() {
            let mut fields = line.split_whitespace();
            let Some(key) = fields.next() else { continue };
            if key.starts_with('#') || key != name {
                continue;
            }
            let values = fields
                .map(|s| s.parse::<i64>())
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|_| self.fail(at))?;
            return Ok(Some(values));
        }
        Ok(None)
    }
    fn binding(&mut self, name: &str, scalar: bool, at: usize) -> Result<u32> {
        if let Some(values) = self.sample(name, at)? {
            return match values.as_slice() {
                [a] if scalar => self.num(*a),
                [p, m, o, f, n]
                    if !scalar
                        && values.iter().all(|v| (0..=u32::MAX as i64).contains(v))
                        && p + m + o <= *n =>
                {
                    self.cell([*p, *m, *o, *f, *n])
                }
                _ => Err(self.fail(at)),
            };
        }
        if scalar {
            self.num(1)
        } else {
            self.cell([0; 5])
        }
    }
    fn walk(&mut self, n: &Node, env: &mut Env) -> Result<()> {
        let at = n.start;
        match n.name.as_str() {
            "rule_decl" | "type_decl" | "record_decl" | "doc" | "quarantine_blk" => (),
            "scope_decl" | "view_decl" => {
                let span = one(n, "window").unwrap();
                let u = self
                    .word(span.start + 1)
                    .parse::<i64>()
                    .map_err(|_| self.fail(at))?;
                let v = self.word(span.start + 3).parse::<i64>().unwrap_or(u);
                self.window = (v - u).clamp(0, 128);
                for k in &n.children {
                    self.walk(k, env)?
                }
            }
            "input_decl" => {
                // A0 modules are parameterized. Supply a finite sample frame
                // when the caller has not supplied a journal binding.
                let name = self.word(at + 1);
                let v = self.binding(
                    name,
                    matches!(self.word(at + 3), "num" | "addr" | "trit"),
                    at,
                )?;
                env.insert(name.into(), v);
            }
            "store_decl" => {
                let cap = self.word(n.end - 2).parse().map_err(|_| self.fail(at))?;
                let mut keys = Vec::new();
                if let Some(points) = self.sample(self.word(at + 1), at)? {
                    for point in points {
                        keys.push(self.num(point)?)
                    }
                }
                let v = self.push(Store, &keys, cap, "", at)?;
                env.insert(self.word(at + 1).into(), v);
            }
            "const_decl" if self.word(at) == "nuclide" => {
                let value = self.leaf(n.end - 2, env)?;
                env.insert(self.word(at + 1).to_owned(), value);
            }
            "const_decl" | "carrier_decl" | "let_stmt" => {
                let exp = one(n, "expr").ok_or_else(|| self.fail(at))?;
                let v = self.expr(exp, env)?;
                env.insert(self.word(at + 1).into(), v);
            }
            "recv_stmt" | "tap_recv_stmt" => {
                let name = self.word(n.end - 2);
                let v = if n.name == "recv_stmt" {
                    self.p.stream = true;
                    self.push(Code::Token, &[], 0, "", at)?
                } else {
                    self.binding(self.word(at + 1), false, at)?
                };
                env.insert(name.into(), v);
            }
            "send_stmt" => {
                let v = self.expr(one(n, "expr").unwrap(), env)?;
                if self.p.stream {
                    self.push(Send, &[v], 0, "", at)?;
                } else {
                    let slot = self.push(Place, &[v], 2, "", at)?;
                    self.report(self.word(n.end - 2), slot, at)?;
                }
            }
            "shed_stmt" => {
                let mut args = Vec::new();
                for e in children(n, "expr") {
                    args.push(self.expr(e, env)?)
                }
                let b = one(n, "bind_target").unwrap();
                for (i, slot) in children(b, "id").enumerate() {
                    let v = self.push(if i == 0 { Admit } else { Leftover }, &args, 0, "", at)?;
                    let sink = if i == 0 && self.word(b.start - 1) == "next" {
                        1 + 4 * self.window
                    } else {
                        0
                    };
                    let v = self.push(Place, &[v], sink, "", at)?;
                    env.insert(self.word(slot.start).into(), v);
                }
            }
            "commit_stmt" | "obs_bind_stmt" | "offer_stmt" => {
                let v = self.expr(one(n, "expr").unwrap(), env)?;
                let sink = one(n, "live_or_obs")
                    .map(|k| self.word(k.start))
                    .unwrap_or("observe");
                let retain = matches!(sink, "next" | "closure" | "beat") as i64;
                let v = self.push(Place, &[v], retain + 4 * self.window, "", at)?;
                let name = self.word(n.end - 2);
                env.insert(name.into(), v);
                self.report(name, v, at)?;
            }
            "bind_row" if self.word(at) == "read" => {
                let source = one(n, "qual_id").unwrap();
                let v = *env
                    .get(self.word(source.end - 1))
                    .ok_or_else(|| self.fail(at))?;
                env.insert(self.word(at + 1).into(), v);
            }
            "audit_blk" | "bind_row" | "refuse_stmt" => {
                for e in children(n, "predicate") {
                    let mut v = self.expr(e, env)?;
                    if n.name == "refuse_stmt" {
                        v = self.push(Not, &[v], 0, "", at)?
                    }
                    let site = (e.start..e.end)
                        .find(|&i| matches!(self.word(i), "==" | "!=" | "<" | ">" | ">=" | "<="))
                        .unwrap_or(e.start);
                    self.push(Assert, &[v], 0, "", site)?;
                    if (e.start..e.end)
                        .filter(|&i| matches!(self.word(i), "∂" | "@d"))
                        .count()
                        >= 2
                    {
                        *self.p.locations.last_mut().unwrap() =
                            Error::new("algebra", 601, self.t[site].line, self.t[site].col)
                    }
                }
            }
            _ => {
                for kid in &n.children {
                    self.walk(kid, env)?
                }
            }
        }
        Ok(())
    }
}
pub fn lower(t: &[Token], root: &Node) -> Result<Program> {
    let mut b = Builder {
        t,
        rules: BTreeMap::new(),
        p: Program::default(),
        depth: 0,
        guard: 0,
        window: 0,
        bindings: match std::env::var_os("AO_BINDINGS") {
            Some(path) => std::fs::read_to_string(path).map_err(crate::access)?,
            None => include_str!("../../tools/sample.inputs").to_owned(),
        },
        constants: BTreeMap::new(),
    };
    b.p.journal = journal(t);
    for top in children(root, "top_decl") {
        if let Some(rule) = one(top, "rule_decl") {
            b.rules.insert(t[rule.start + 1].text.clone(), rule);
        }
        if let Some(ty) = one(top, "type_decl") {
            for (i, v) in children(ty, "variant_decl").enumerate() {
                b.constants.insert(t[v.start + 1].text.clone(), i as i64);
            }
        }
    }
    b.walk(root, &mut Env::new())?;
    if b.rules.contains_key("main") {
        let out = b.call("main", &[], 0)?;
        b.report("main", out, 0)?;
    }
    // Include the operative digest even on passive editions without calls.
    if b.p.ops.is_empty() {
        let j = b.p.journal.clone();
        let v = b.push(Text, &[], 0, &j, 0)?;
        b.report("journal", v, 0)?;
    }
    Ok(b.p)
}
