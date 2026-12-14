use super::{scan, Node, Token};
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Sym {
    Lit(&'static str),
    Class(&'static str),
    Name(usize),
}

struct Rule {
    lhs: usize,
    rhs: Vec<Sym>,
}

#[derive(Default)]
pub(super) struct Grammar {
    names: Vec<&'static str>,
    ids: HashMap<&'static str, usize>,
    by_lhs: Vec<Vec<usize>>,
    rules: Vec<Rule>,
    duplicates: usize,
    pub(super) ops: Vec<&'static str>,
}

struct Reader {
    rest: &'static str,
    grammar: Grammar,
}

impl Reader {
    fn take(&mut self, n: usize) -> &'static str {
        let (s, r) = self.rest.split_at(n);
        self.rest = r;
        s
    }

    fn peek(&mut self) -> u8 {
        self.rest = self.rest.trim_start();
        while self.rest.starts_with("(*") {
            self.take(self.rest.find("*)").expect("closed comment") + 2);
            self.rest = self.rest.trim_start();
        }
        self.rest.as_bytes().first().copied().unwrap_or(0)
    }

    fn expect(&mut self, c: u8) {
        assert_eq!(self.peek(), c, "invalid embedded grammar");
        self.take(1);
    }

    fn word(&mut self) -> &'static str {
        self.peek();
        let n = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        assert!(n > 0, "missing EBNF name");
        self.take(n)
    }

    fn id(&mut self, name: &'static str) -> usize {
        if let Some(&id) = self.grammar.ids.get(name) {
            return id;
        }
        let g = &mut self.grammar;
        let id = g.names.len();
        g.names.push(name);
        g.by_lhs.push(Vec::new());
        // Unnamed synthetic nonterminals for (), [] and {}.
        if !name.is_empty() {
            g.ids.insert(name, id);
        }
        id
    }

    fn unit(&mut self) -> Sym {
        match self.peek() {
            b'"' => {
                self.take(1);
                let n = self.rest.find('"').unwrap();
                let val = self.take(n);
                self.take(1);
                let literal = if val == "\\\\" { "\\" } else { val };
                if !literal.as_bytes()[0].is_ascii_alphanumeric() {
                    self.grammar.ops.push(literal);
                }
                Sym::Lit(literal)
            }
            b'?' => {
                self.take(1);
                let class = self.word();
                self.expect(b'?');
                Sym::Class(class)
            }
            k @ (b'[' | b'(' | b'{') => {
                self.take(1);
                let id = self.id("");
                if k != b'(' {
                    self.add(id, Vec::new());
                }
                self.alternatives(id, k == b'{');
                self.expect(if k == b'(' { b')' } else { k + 2 });
                Sym::Name(id)
            }
            _ => {
                let name = self.word();
                Sym::Name(self.id(name))
            }
        }
    }

    fn add(&mut self, lhs: usize, rhs: Vec<Sym>) {
        let g = &mut self.grammar;
        g.by_lhs[lhs].push(g.rules.len());
        g.rules.push(Rule { lhs, rhs });
    }

    fn alternatives(&mut self, lhs: usize, repeat: bool) {
        loop {
            let mut rhs = Vec::new();
            // Left recursion keeps long lists linear in the chart.
            if repeat {
                rhs.push(Sym::Name(lhs));
            }
            rhs.push(self.unit());
            while self.peek() == b',' {
                self.take(1);
                rhs.push(self.unit());
            }
            self.add(lhs, rhs);
            if self.peek() != b'|' {
                break;
            }
            self.take(1);
        }
    }
}

#[derive(Copy, Clone)]
struct Item {
    prod: usize,
    start: usize,
    dot: usize,
    chain: usize,
}

impl Item {
    fn initial(prod: usize, start: usize) -> Self {
        Self {
            prod,
            start,
            dot: 0,
            chain: 0,
        }
    }
}

#[derive(Default)]
struct Column {
    items: Vec<Item>,
    cursor: usize,
}

impl Column {
    // The grammar contract distinguishes zero, exactly one and two or more
    // parses. Saturating at two preserves those answers for both + and ×.
    fn available(&self, p: Item) -> bool {
        let mut n = 0;
        for q in &self.items {
            if q.prod == p.prod && q.start == p.start && q.dot == p.dot {
                n += 1;
                if p.dot == 0 || n == 2 {
                    return false;
                }
            }
        }
        true
    }
}

struct Link {
    prev: usize,
    child: Item,
    end: usize,
}

#[derive(Default)]
struct Forest {
    links: Vec<Link>,
    build: bool,
}

impl Forest {
    fn complete(&mut self, c: &mut Column, parent: Item, child: Item, end: usize) {
        let mut next = Item {
            dot: parent.dot + 1,
            ..parent
        };
        if c.available(next) {
            if self.build {
                self.links.push(Link {
                    prev: parent.chain,
                    child,
                    end,
                });
                next.chain = self.links.len();
            }
            c.items.push(next);
        }
    }

    fn node(&self, g: &Grammar, item: Item, end: usize) -> Node {
        let shell = |it: Item, end| Node {
            name: g.names[g.rules[it.prod].lhs].to_owned(),
            start: it.start,
            end,
            children: Vec::new(),
        };
        let mut root = shell(item, end);
        // A predecessor chain runs right to left. Flatten unnamed groups
        // here only, keeping expression grouping intact for diagnostics.
        let mut stack = vec![(item.chain, &mut root)];
        let mut pending = Vec::new();
        let mut links = Vec::new();
        while let Some((chain, node)) = stack.pop() {
            pending.push(chain);
            while let Some(index) = pending.pop() {
                if index == 0 {
                    continue;
                }
                let link = &self.links[index - 1];
                pending.push(link.prev);
                if g.names[g.rules[link.child.prod].lhs].is_empty() {
                    pending.push(link.child.chain);
                } else {
                    links.push(link);
                }
            }
            node.children
                .extend(links.iter().rev().map(|l| shell(l.child, l.end)));
            stack.extend(
                links
                    .drain(..)
                    .rev()
                    .map(|l| l.child.chain)
                    .zip(&mut node.children),
            );
        }
        root
    }
}

impl Grammar {
    pub(super) fn read(source: &'static str) -> Self {
        let mut r = Reader {
            rest: source,
            grammar: Self::default(),
        };
        while r.peek() != 0 {
            let name = r.word();
            let id = r.id(name);
            if !r.grammar.by_lhs[id].is_empty() {
                r.grammar.duplicates += 1;
            }
            r.expect(b'=');
            r.alternatives(id, false);
            r.expect(b';');
        }
        r.grammar
            .ops
            .sort_unstable_by_key(|s| std::cmp::Reverse(s.len()));
        r.grammar
    }

    pub(super) fn stats(&self) -> (usize, usize, usize, usize) {
        let mut seen = vec![false; self.names.len()];
        let mut todo = vec![self.ids["module"]];
        while let Some(id) = todo.pop() {
            if seen[id] {
                continue;
            }
            seen[id] = true;
            for &p in &self.by_lhs[id] {
                for sym in &self.rules[p].rhs {
                    if let Sym::Name(nt) = sym {
                        todo.push(*nt);
                    }
                }
            }
        }
        let mut undefined = 0;
        let mut reached = 0;
        for &id in self.ids.values() {
            if self.by_lhs[id].is_empty() {
                undefined += 1;
            } else if seen[id] {
                reached += 1;
            }
        }
        (
            self.ids.len() - undefined,
            reached,
            undefined,
            self.duplicates,
        )
    }

    fn symbol(&self, item: Item) -> Option<Sym> {
        self.rules[item.prod].rhs.get(item.dot).copied()
    }

    // Earley recognition. Predictions are shared by rule and position.
    // Completed alternatives have independent predecessors, even if their
    // spans coincide. A nullable completion and its waiter meet exactly
    // once, when the latter of the two leaves the work queue.
    pub(super) fn run(&self, t: &[Token], build: bool) -> (usize, Option<Node>, usize) {
        let root = self.ids["module"];
        let mut chart = Vec::<Column>::with_capacity(t.len() + 1);
        let mut forest = Forest {
            build,
            ..Forest::default()
        };
        chart.push(Column::default());
        for &prod in &self.by_lhs[root] {
            chart[0].items.push(Item::initial(prod, 0));
        }
        let mut accepted = 0;
        let mut full = None;
        for pos in 0..=t.len() {
            let mut next = Column::default();
            let (earlier, here) = chart.split_at_mut(pos);
            let c = &mut here[0];
            while c.cursor < c.items.len() {
                let i = c.cursor;
                c.cursor += 1;
                let item = c.items[i];
                match self.symbol(item) {
                    Some(Sym::Name(nt)) => {
                        for &p in &self.by_lhs[nt] {
                            let child = Item::initial(p, pos);
                            if c.available(child) {
                                c.items.push(child);
                            }
                        }
                        for j in 0..i {
                            let child = c.items[j];
                            if child.start == pos
                                && self.rules[child.prod].lhs == nt
                                && self.symbol(child).is_none()
                            {
                                forest.complete(c, item, child, pos);
                            }
                        }
                    }
                    Some(sym) => {
                        let Some(token) = t.get(pos) else {
                            continue;
                        };
                        let matches = match sym {
                            Sym::Class(k) => scan::class(&token.text) == k,
                            Sym::Lit(s) => token.text == s,
                            _ => unreachable!(),
                        };
                        if matches {
                            let advance = Item {
                                dot: item.dot + 1,
                                ..item
                            };
                            if next.available(advance) {
                                next.items.push(advance);
                            }
                        }
                    }
                    None => {
                        let nt = self.rules[item.prod].lhs;
                        if nt == root && item.start == 0 && pos == t.len() {
                            accepted += 1;
                            full = Some(item);
                        }
                        let count = if item.start == pos {
                            i
                        } else {
                            earlier[item.start].items.len()
                        };
                        for j in 0..count {
                            let parent = if item.start == pos {
                                c.items[j]
                            } else {
                                earlier[item.start].items[j]
                            };
                            if matches!(self.symbol(parent),Some(Sym::Name(q)) if q==nt) {
                                forest.complete(c, parent, item, pos);
                            }
                        }
                    }
                }
            }
            if pos < t.len() && next.items.is_empty() {
                return (0, None, pos);
            }
            if pos < t.len() {
                chart.push(next);
            }
        }
        let tree = if build && accepted == 1 {
            full.map(|p| forest.node(self, p, t.len()))
        } else {
            None
        };
        (accepted, tree, t.len())
    }
}
