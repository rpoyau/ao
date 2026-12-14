//! Direct recognition of the canonical grammar. Lexical classes are disjoint
//! from the ten reserved word atoms. All viable alternatives survive until
//! the complete module has been recognized.
use crate::Error;

#[path = "front/grammar.rs"]
mod grammar;
#[path = "front/scan.rs"]
mod scan;
#[path = "front/semantics.rs"]
mod semantics;

pub use scan::lex;
pub use semantics::check;

#[derive(Debug, Clone)]
pub struct Token {
    pub text: String,
    pub line: usize,
    pub col: usize,
}

impl Token {
    fn fail(&self, stage: &'static str, code: usize) -> Error {
        Error::new(stage, code, self.line, self.col)
    }
}

/// Half-open token span. Grammar helper nodes are erased, named productions
/// are preserved. Literal terminals reside in the original token stream.
#[derive(Debug)]
pub struct Node {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub children: Vec<Node>,
}

// One group can span many named precedence levels. Keep arena handoff and
// disposal iterative even on a 2 MiB compiler stack.
impl Clone for Node {
    fn clone(&self) -> Self {
        let shell = |n: &Node| Node {
            name: n.name.clone(),
            start: n.start,
            end: n.end,
            children: Vec::with_capacity(n.children.len()),
        };
        let mut result = shell(self);
        let mut stack = vec![(self, &mut result)];
        while let Some((source, dest)) = stack.pop() {
            dest.children.extend(source.children.iter().map(shell));
            stack.extend(source.children.iter().zip(&mut dest.children));
        }
        result
    }
}
impl Drop for Node {
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut child) = stack.pop() {
            stack.append(&mut child.children);
        }
    }
}

const EBNF: &str = include_str!("../../spec/grammar/ao.ebnf");
const RESERVED: [&str; 10] = [
    "and", "or", "not", "div", "dot", "sum", "yro", "vkick", "flip0H", "pass0",
];

pub fn parse(t: &[Token]) -> Result<Node, Error> {
    scan::guard(t)?;
    let grammar = grammar::Grammar::read(EBNF);
    let (ways, root, end) = grammar.run(t, true);
    if ways == 1 {
        return Ok(root.expect("unique derivation"));
    }
    Err(t.get(end).or(t.last()).map_or_else(
        || Error::new("parse", 203, 1, 1),
        |token| token.fail("parse", 203),
    ))
}

pub fn audit() -> Result<String, Error> {
    let g = grammar::Grammar::read(EBNF);
    let stats = g.stats();
    let fail = || Error::new("parse", 203, 1, 1);
    if stats != (126, 126, 0, 0) {
        return Err(fail());
    }

    // Ensure distinct derivations with the same end offset are counted.
    let test = grammar::Grammar::read("module = [ \"x\" ], { \"x\" } ;");
    let word = |s: &str| Token {
        text: s.to_owned(),
        line: 1,
        col: 1,
    };
    if test.run(&[word("x")], false).0 != 2
        || test.run(&[word("y")], false).0 != 0
        || test.run(&[], false).0 != 1
    {
        return Err(fail());
    }
    let broken = grammar::Grammar::read("module = missing ; isolated = \"x\" ; isolated = \"y\" ;");
    if broken.stats() != (2, 1, 1, 1) {
        return Err(fail());
    }

    let probes = [
        "not - 1 == 0",
        "not(1) == 0",
        "not (1 == 0)",
        "¬ - 1 == 0",
        "sum - 1",
        "sum(x)",
        "sum x",
        "sum sum(x)",
        "x vkick",
        "(a : b yro)",
        "pass0 | flip0H",
        "total / 2",
        "total ÷ 2",
        "total div 2",
        "total dot x",
        "notable + sum1",
        "0t+",
        "\"\\n\"",
        "sum(1)",
        "sum x vkick",
        "sum x yro",
        "a : b yro",
        "∑(x)",
        "⊙ | ↺",
        "∂(∂x)",
        "#(a | 0_H | b)",
    ];
    let rule = |s: &str| {
        format!("substrate pure\nrule Probe(x: num, a: num, b: num, total: num, notable: num, sum1: num) -> num:\n    yield {s}\n")
    };
    for (i, fragment) in probes.iter().enumerate() {
        let src = if i < 4 {
            format!("substrate surface\nbinding Check over Source:\n    require {fragment}\n")
        } else {
            rule(fragment)
        };
        let (n, _, _) = g.run(&lex(&src)?, false);
        if n != 1 {
            return Err(fail());
        }
    }
    // In particular neither suffix can supply the missing operand of sum.
    for fragment in [
        "sum vkick",
        "sum yro",
        "sum / 2",
        "sum ÷ 2",
        "sum div 2",
        "sum dot x",
        "0t",
        "\"\\q\"",
    ] {
        if let Ok(ts) = lex(&rule(fragment)) {
            if g.run(&ts, false).0 != 0 {
                return Err(fail());
            }
        }
    }
    for word in RESERVED {
        let src = format!("substrate pure\nrule {word}() -> num:\n    yield 1\n");
        if g.run(&lex(&src)?, false).0 != 0 {
            return Err(fail());
        }
    }
    Ok(format!("rules={} reachable={} undefined={} dead={} duplicates={} grammar_probes={} unique={} excluded=8 reserved=10\n",
        stats.0,stats.1,stats.2,stats.0-stats.1,stats.3,probes.len(),probes.len()))
}
