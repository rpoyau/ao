//! Static phase, edge, and storage provenance. A fact belongs to a parsed
//! value and carries its original scalar position through grouping.
use super::{Error, Node, Token};
use std::collections::{HashMap, HashSet};

// An offset has meaning only in its owner's arena. A merged expression can
// contain references to several owners, which cannot share a retained root.
#[derive(Clone, Copy, Default, PartialEq)]
enum Origin {
    #[default]
    Scalar,
    Owner(u64),
    Mixed,
}

impl Origin {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Scalar, x) | (x, Self::Scalar) => x,
            (a, b) if a == b => a,
            _ => Self::Mixed,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Fact<'a> {
    name: Option<&'a str>,
    scalar: Option<u64>,
    rank: usize,
    open: bool,
    folded: bool,
    observed: bool,
    origin: Origin,
    scratch: bool,
    at: usize,
}

impl Fact<'_> {
    fn join(&mut self, other: Self) {
        self.rank = self.rank.max(other.rank);
        self.open |= other.open;
        self.folded |= other.folded;
        self.observed |= other.observed;
        self.origin = self.origin.merge(other.origin);
        self.scratch |= other.scratch;
    }

    fn count(&mut self) {
        self.open = false;
        self.origin = Origin::Scalar;
        self.scratch = false;
        self.scalar = None;
    }
}

#[derive(Default)]
struct Scope<'a> {
    values: HashMap<&'a str, Fact<'a>>,
    graph: HashMap<&'a str, HashSet<&'a str>>,
    cells: HashMap<(u64, u64), bool>,
    results: HashMap<&'a str, Fact<'a>>,
    result: Fact<'a>,
    started: bool,
    width: u64,
}

impl<'a> Scope<'a> {
    fn connected(&self, a: &str, b: &str) -> bool {
        self.graph.get(a).is_some_and(|links| links.contains(b))
    }

    fn edge(&mut self, t: &[Token], n: &Node, v: &[Fact<'a>]) -> Result<(), Error> {
        let a = v[0].name.unwrap();
        let b = v[1].name.unwrap();
        let arrow = &t[n.children[0].end];
        if !self.values.contains_key(a) || !self.values.contains_key(b) {
            return Err(arrow.fail("check", 302));
        }
        // At insertion, a complete four-vertex clique exists iff the
        // common neighbors of the endpoints have an edge between them.
        if let (Some(xs), Some(ys)) = (self.graph.get(a), self.graph.get(b)) {
            for &x in xs.intersection(ys) {
                if self.graph[x]
                    .iter()
                    .any(|y| x != *y && xs.contains(y) && ys.contains(y))
                {
                    return Err(arrow.fail("check", 207));
                }
            }
        }
        self.graph.entry(a).or_default().insert(b);
        self.graph.entry(b).or_default().insert(a);
        Ok(())
    }

    fn arena(&mut self, t: &[Token], call: usize, args: &[Fact]) -> Result<Fact<'a>, Error> {
        let refuse = |index: usize| t[index].fail("arena", 305);
        if args.len() != 6 {
            return Err(refuse(call));
        }
        let mut cells = [0_u64; 6];
        for (i, a) in args.iter().enumerate() {
            cells[i] = a.scalar.ok_or_else(|| refuse(a.at))?;
        }
        let [owner, offset, address, color, left, right] = cells;
        if offset % 64 != 0 {
            return Err(refuse(args[1].at));
        }
        if address > u32::MAX as u64 || address & 3 == 3 {
            return Err(refuse(args[2].at));
        }
        if color > 1 {
            return Err(refuse(args[3].at));
        }
        for (field, link) in [(4, left), (5, right)] {
            let arg = args[field];
            if arg.origin.merge(Origin::Owner(owner)) == Origin::Mixed
                || (color == 1 && arg.scratch)
            {
                return Err(refuse(arg.at));
            }
            if link == 0 {
                continue;
            }
            let retained = self.cells.get(&(owner, link));
            if link % 64 != 0 || retained.is_none() || color == 1 && retained == Some(&false) {
                return Err(refuse(args[field].at));
            }
        }
        if self.cells.get(&(owner, offset)) == Some(&true) && color == 0 {
            return Err(refuse(args[3].at));
        }
        self.cells.insert((owner, offset), color == 1);
        Ok(Fact {
            at: call,
            scalar: Some(offset),
            origin: Origin::Owner(owner),
            scratch: color == 0,
            ..Fact::default()
        })
    }

    fn call(&mut self, t: &[Token], at: usize, args: &[Fact<'a>]) -> Result<Fact<'a>, Error> {
        let callee = &t[at];
        let mut result = Fact {
            at,
            ..Fact::default()
        };
        for f in args {
            result.join(*f);
        }
        match callee.text.as_str() {
            "ArenaCell" => return self.arena(t, at, args),
            "field_of" => {
                let mut unique = HashSet::new();
                if args
                    .iter()
                    .filter_map(|x| x.name)
                    .any(|id| !unique.insert(id))
                {
                    return Err(callee.fail("check", 207));
                }
            }
            "fold" => result.folded = true,
            "fuse" if result.folded => return Err(callee.fail("check", 302)),
            name => {
                if let Some(&declared) = self.results.get(name) {
                    result.join(declared);
                    result.scalar = declared.scalar;
                }
            }
        }
        Ok(result)
    }

    fn calculate(
        &mut self,
        t: &'a [Token],
        n: &Node,
        parent: Option<&Node>,
        v: &[Fact<'a>],
    ) -> Result<Fact<'a>, Error> {
        let head = &t[n.start];
        let mut value = Fact {
            at: n.start,
            ..Fact::default()
        };
        if v.len() == 1 {
            value = v[0];
        } else {
            for child in v {
                value.join(*child);
            }
        }
        match n.name.as_str() {
            "id" => {
                let name = head.text.as_str();
                value = self.values.get(name).copied().unwrap_or_default();
                value.name = Some(name);
                value.at = n.start;
            }
            "uint" => value.scalar = head.text.parse().ok(),
            "type_expr" => {
                value = Fact {
                    open: head.text == "open" && n.end > n.start + 1,
                    at: n.start,
                    ..Fact::default()
                }
            }
            "rule_body" if !n.children.iter().any(|c| c.name == "res_arm") => {
                // Only the returned expression contributes to a signature.
                // A local let, even one holding a scratch cell, is private.
                if let Some((_, &ret)) = n.children.iter().zip(v).find(|(c, _)| c.name == "expr") {
                    self.result.join(ret);
                    if ret.origin != Origin::Scalar {
                        self.result.scalar = ret.scalar;
                    }
                }
            }
            "res_arm" => {
                if let Some((_, &ret)) = n.children.iter().zip(v).find(|(c, _)| c.name == "expr") {
                    self.result.join(ret);
                }
            }
            "expr_list" if parent.is_some_and(|p| p.name == "primary_expr") => {
                value = self.call(t, parent.unwrap().start, v)?;
            }
            "primary_expr"
                if n.children.first().is_some_and(|c| c.name == "id") && n.end > n.start + 1 =>
            {
                // With no arguments expr_list is absent.
                value = if v.len() == 1 {
                    self.call(t, n.start, &[])?
                } else {
                    v[1]
                };
            }
            "unary_expr" if v.len() > 1 => {
                if head.text == "#" {
                    value.count();
                }
            }
            "postfix_expr" if v.len() > 1 => {
                // Projecting a count cannot promote an open value.
                value = v[0];
                value.name = None;
                value.scalar = None;
                for op in &n.children[1..] {
                    if t[op.start].text == "."
                        && matches!(
                            t[op.start + 1].text.as_str(),
                            "cells" | "grade" | "n_open" | "n_plus" | "n_minus" | "lineages"
                        )
                    {
                        value.count();
                    }
                }
            }
            "cut_expr" if v.len() > 1 => {
                value.rank += 1;
                if value.rank > 32 {
                    let at = if n.start > 0 && t[n.start - 1].text == "(" {
                        n.start - 1
                    } else {
                        n.start
                    };
                    return Err(t[at].fail("verify", 303));
                }
            }
            "add_expr" if v.len() > 1 => {
                let mut lhs = v[0];
                for i in (1..v.len()).step_by(2) {
                    let op = &t[n.children[i].start];
                    if matches!(op.text.as_str(), "-" | ".-") && lhs.open && v[i + 1].open {
                        return Err(op.fail("check", 306));
                    }
                    lhs.join(v[i + 1]);
                }
            }
            "contact_expr" if v.len() == 2 => {
                if !v[0]
                    .name
                    .zip(v[1].name)
                    .is_some_and(|(a, b)| self.connected(a, b))
                {
                    return Err(t[n.children[0].end].fail("check", 302));
                }
            }
            "rcd_edge_decl" => self.edge(t, n, v)?,
            "window" if v.len() == 2 => {
                let from = v[0].scalar.ok_or_else(|| t[v[0].at].fail("verify", 303))?;
                let end = v[1].scalar.ok_or_else(|| t[v[1].at].fail("verify", 303))?;
                if end <= from {
                    return Err(t[v[1].at].fail("verify", 303));
                }
                self.width = end - from;
            }
            "opt_item"
                if matches!(
                    v[0].name,
                    Some("cap" | "retained" | "ring_cells" | "horizon")
                ) =>
            {
                if v[1].scalar.is_some_and(|x| x > 128) {
                    return Err(t[v[1].at].fail("verify", 303));
                }
            }
            "input_decl" | "param_item" | "let_stmt" | "const_decl" | "store_decl"
            | "carrier_decl" => {
                let id = v[0].name.unwrap();
                let mut assigned = v[1];
                if n.name == "carrier_decl" {
                    assigned.join(v[2]);
                }
                if n.name == "store_decl" && v.last().unwrap().scalar == Some(0) {
                    return Err(t[v.last().unwrap().at].fail("verify", 303));
                }
                self.values.insert(id, assigned);
            }
            "commit_stmt" | "recv_stmt" | "shed_stmt" | "obs_bind_stmt" | "tap_recv_stmt"
            | "send_stmt" => {
                let effect = n.children.iter().find(|x| x.name == "effect_op").unwrap();
                let action = &t[effect.end];
                let send = n.name == "send_stmt";
                let mut source = Fact::default();
                for (node, &fact) in n.children.iter().zip(v) {
                    if node.name == "expr" {
                        source.join(fact);
                        source.scalar = fact.scalar;
                    }
                }
                let passive = action.text == "observe";
                if !passive {
                    if self.width > 128 && !send {
                        return Err(action.fail("verify", 303));
                    }
                    if source.open && !(send && t[effect.end + 1].text.starts_with("/between/")) {
                        return Err(action.fail("check", 306));
                    }
                    if source.scratch || source.origin == Origin::Mixed {
                        return Err(action.fail("arena", 305));
                    }
                    for (target, stored) in n.children.iter().zip(v) {
                        if target.name == "bind_target"
                            && source.origin.merge(stored.origin) == Origin::Mixed
                        {
                            return Err(action.fail("arena", 305));
                        }
                    }
                    if source.observed {
                        return Err(action.fail("verify", 304));
                    }
                }
                if !send {
                    let target = n
                        .children
                        .iter()
                        .find(|x| matches!(x.name.as_str(), "bind_target" | "id"))
                        .unwrap();
                    let mut bind = |id: &Node, tail: bool| {
                        let mut assigned = source;
                        assigned.open |= tail && n.name == "shed_stmt";
                        assigned.observed = passive;
                        self.values.insert(&t[id.start].text, assigned);
                    };
                    if target.name == "id" {
                        bind(target, false);
                    } else {
                        for (i, id) in target.children.iter().enumerate() {
                            bind(id, i == 1);
                        }
                    }
                }
            }
            "not_pred" if v.len() == 3 && n.children[1].name == "cmp_op" => {
                if let (Some(a), Some(b)) = (v[0].name, v[2].name) {
                    let digest = |s: &str| matches!(s, "digest_on" | "digest_off" | "digest_swap");
                    if digest(a)
                        && digest(b)
                        && v[0].scalar.zip(v[2].scalar).is_some_and(|(x, y)| x != y)
                    {
                        return Err(t[n.children[1].start].fail("verify", 306));
                    }
                }
            }
            _ => (),
        }
        Ok(value)
    }

    // Postorder without recursive descent. Grouping produces an identity
    // transfer of the child fact, independent of nesting depth.
    fn walk(&mut self, t: &'a [Token], root: &Node) -> Result<(), Error> {
        let mut stack = vec![(root, 0, None)];
        let mut values = Vec::new();
        while let Some((n, i, parent)) = stack.pop() {
            if i == 0 && n.name == "stage_or_lift" {
                if self.started {
                    for value in self.values.values_mut() {
                        value.folded = false;
                    }
                    self.cells.retain(|_, retained| *retained);
                }
                self.started = true;
            }
            if i < n.children.len() {
                stack.push((n, i + 1, parent));
                stack.push((&n.children[i], 0, Some(n)));
            } else {
                let lo = values.len() - n.children.len();
                let f = self.calculate(t, n, parent, &values[lo..])?;
                values.truncate(lo);
                values.push(f);
            }
        }
        Ok(())
    }
}

pub fn check(t: &[Token], tree: &Node) -> Result<(), Error> {
    let tops = tree
        .children
        .iter()
        .filter(|n| n.name == "top_decl")
        .flat_map(|n| &n.children);
    let rules = tops.clone().filter(|n| n.name == "rule_decl");
    let mut results = HashMap::new();
    let mut declarations = HashMap::new();
    for rule in rules.clone() {
        declarations.insert(t[rule.start + 1].text.as_str(), rule);
        let open = rule
            .children
            .iter()
            .any(|n| n.name == "type_expr" && t[n.start].text == "open" && n.end > n.start + 1);
        results.insert(
            t[rule.start + 1].text.as_str(),
            Fact {
                open,
                ..Fact::default()
            },
        );
    }
    // Resolve helpers before their callers, including forward references.
    // Recursive calls can already see the declared open signature. Local
    // cells and bindings stay private to each invocation of the walker.
    let mut seen = HashSet::new();
    let mut schedule = Vec::new();
    let mut pending = Vec::new();
    for root in rules {
        pending.push((root, false));
        while let Some((rule, done)) = pending.pop() {
            if done {
                schedule.push(rule);
                continue;
            }
            if !seen.insert(rule.start) {
                continue;
            }
            pending.push((rule, true));
            let mut nodes = vec![rule];
            while let Some(n) = nodes.pop() {
                if n.name == "primary_expr"
                    && n.end > n.start + 1
                    && n.children.first().is_some_and(|c| c.name == "id")
                {
                    if let Some(&callee) = declarations.get(t[n.start].text.as_str()) {
                        pending.push((callee, false));
                    }
                }
                nodes.extend(&n.children);
            }
        }
    }
    for rule in schedule {
        let mut scope = Scope {
            results,
            ..Scope::default()
        };
        scope.walk(t, rule)?;
        results = scope.results;
        let result = results.get_mut(t[rule.start + 1].text.as_str()).unwrap();
        result.join(scope.result);
        result.scalar = scope.result.scalar;
    }
    for top in tops.filter(|n| n.name != "rule_decl") {
        let mut scope = Scope {
            results,
            ..Scope::default()
        };
        scope.walk(t, top)?;
        results = scope.results;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::front::{check, lex, parse};

    fn verdict(body: &str) -> Result<(), (&'static str, usize)> {
        let t = lex(&format!("substrate pure\n{body}\n")).unwrap();
        let ast = parse(&t).unwrap();
        check(&t, &ast).map_err(|e| (e.stage, e.gate))
    }

    #[test]
    fn retained_sinks_follow_grouped_scratch() {
        let input="scope A over (0, 8]:\n    literal x = ArenaCell(1, 64, 1, 0, 0, 0)\n    literal y = (((x)))\n    at Cut:";
        for action in ["next", "beat", "closure"] {
            assert_eq!(
                verdict(&format!("{input}\n        (y) => {action} target")),
                Err(("arena", 305))
            );
        }
        assert_eq!(
            verdict(&format!("{input}\n        (y) => observe target")),
            Ok(())
        );
        assert_eq!(
            verdict(&format!("{input}\n        #y => next target")),
            Ok(())
        );
    }

    #[test]
    fn owner_is_part_of_a_link_even_when_offsets_match() {
        let source="rule root() -> ArenaCell:\n    let a = ArenaCell(1, 64, 1, 1, 0, 0)\n    let b = ArenaCell(2, 64, 1, 1, 0, 0)";
        for (link, want) in [("a", Ok(())), ("b", Err(("arena", 305)))] {
            let body = format!("{source}\n    yield ArenaCell(1, 128, 1, 1, (({link})), 0)");
            assert_eq!(verdict(&body), want);
        }
    }

    #[test]
    fn fold_expires_between_stages() {
        let first =
            "scope Wave over (0, 8]:\n    input x as num\n    at First:\n        fold(x) => next y";
        let second = "        fuse((y)) => next z";
        assert_eq!(verdict(&format!("{first}\n{second}")), Err(("check", 302)));
        assert_eq!(
            verdict(&format!("{first}\n    at Second:\n{second}")),
            Ok(())
        );
    }

    #[test]
    fn calls_are_typed_without_exporting_locals() {
        let origin = "rule flash() -> open<num>:\n    yield 0_D";
        let scope = "scope Wave over (0, 8]:\n    at Cut:";
        assert_eq!(
            verdict(&format!("{scope}\n        (flash()) => next x\n{origin}")),
            Err(("check", 306))
        );
        let clean="rule pure_number() -> num:\n    let x = flash()\n    let tmp = ArenaCell(1, 64, 1, 0, 0, 0)\n    yield 1";
        assert_eq!(
            verdict(&format!(
                "{origin}\n{clean}\n{scope}\n        pure_number() => next x"
            )),
            Ok(())
        );
        let leak="rule scratch() -> ArenaCell:\n    let x = ArenaCell(1, 64, 1, 0, 0, 0)\n    yield ((x))";
        assert_eq!(
            verdict(&format!("{leak}\n{scope}\n        scratch() => next x")),
            Err(("arena", 305))
        );
    }

    #[test]
    fn grouped_forward_call_cannot_launder_scratch() {
        let src="rule relay() -> ArenaCell:\n    yield (later())\nrule later() -> ArenaCell:\n    yield ArenaCell(1, 64, 1, 0, 0, 0)\nscope S over (0, 8]:\n    at A:\n        ((relay())) => next live";
        assert_eq!(verdict(src), Err(("arena", 305)));
    }
}
