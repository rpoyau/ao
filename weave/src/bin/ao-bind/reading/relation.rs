//! Finite relations. A projection that forgets support is always explicit.
//! Equality of labels is distinct from equality of structural types.
use super::{expr, tree::Event, Result, Tables, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum Kind {
    Vertex,
    Token,
    Channel,
    Path,
    Id,
    Number,
}
use Kind::*;
#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) enum Cell {
    Label(String),
    Scalar(Value),
}
use Cell::*;

impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Label(x) => x.fmt(f),
            Scalar(n) => n.fmt(f),
        }
    }
}
impl Cell {
    pub(super) fn num(n: i128) -> Self {
        Scalar(Value::int(n))
    }
    pub(super) fn value(&self) -> Result<&Value> {
        if let Scalar(v) = self {
            Ok(v)
        } else {
            Err("structural label is not a scalar".into())
        }
    }
}
pub(super) type Row = Vec<Cell>;
pub(super) type Key = Vec<String>;
pub(super) fn key(row: &Row, cols: &[usize]) -> Key {
    cols.iter().map(|&i| row[i].to_string()).collect()
}
pub(super) fn ident(name: &str) -> Result<()> {
    if name.len() > 64
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(format!("invalid name {name}"));
    }
    Ok(())
}

#[derive(Default, Clone)]
pub(super) struct Table {
    pub columns: Vec<(String, Kind)>,
    pub rows: Vec<Row>,
}

impl Table {
    pub fn with(cols: &[(&str, Kind)]) -> Self {
        Self {
            columns: cols.iter().map(|(n, k)| (n.to_string(), *k)).collect(),
            rows: vec![],
        }
    }
    pub fn index(&self, name: &str) -> Result<usize> {
        self.columns
            .iter()
            .position(|(k, _)| k == name)
            .ok_or_else(|| format!("unknown field {name}"))
    }
    pub fn indices(&self, names: &[&str]) -> Result<Vec<usize>> {
        if names.is_empty() || names.iter().collect::<BTreeSet<_>>().len() != names.len() {
            return Err("empty or repeated projection".into());
        }
        names.iter().map(|s| self.index(s)).collect()
    }
    pub fn number(&self, name: &str) -> Result<usize> {
        let i = self.index(name)?;
        if self.columns[i].1 != Number {
            return Err(format!("non-numeric field {name}"));
        }
        Ok(i)
    }
    pub(super) fn add(&mut self, name: &str, k: Kind) -> Result<()> {
        ident(name)?;
        if self.index(name).is_ok() {
            return Err(format!("duplicate field {name}"));
        }
        self.columns.push((name.into(), k));
        Ok(())
    }
    pub fn one(&self, field: &str) -> Result<(Kind, Cell)> {
        let [r] = self.rows.as_slice() else {
            return Err("unbound or ambiguous singleton".into());
        };
        let i = self.index(field)?;
        Ok((self.columns[i].1, r[i].clone()))
    }

    // The same closure of parent links supplies both the ordered visible
    // path (through the previous cut) and the reflexive ancestry relation.
    pub fn native(events: Vec<Event>) -> (Self, Self) {
        let mut commits = Self::with(&[
            ("k", Number),
            ("id", Id),
            ("parent", Id),
            ("token", Token),
            ("sign", Number),
            ("before", Vertex),
            ("after", Vertex),
            ("tip", Number),
            ("bip", Number),
            ("flip", Number),
            ("path", Path),
        ]);
        let mut lineage = Self::with(&[("id", Id), ("ancestor", Id)]);
        let mut past = BTreeMap::<u64, (String, Vec<u64>)>::new();
        past.insert(0, (String::new(), vec![]));
        for e in events {
            let (mut path, mut chain) = past[&e.parent].clone();
            if !path.is_empty() {
                path.push(',')
            }
            path.push_str(&e.before);
            chain.push(e.id);
            for id in &chain {
                lineage
                    .rows
                    .push(vec![Label(e.id.to_string()), Label(id.to_string())]);
            }
            past.insert(e.id, (path.clone(), chain));
            commits.rows.push(vec![
                Cell::num(e.k as i128),
                Label(e.id.to_string()),
                Label(e.parent.to_string()),
                Label(e.token.clone()),
                // The signed reading is a projection. Both fibre roles remain in token.
                Cell::num(match e.token.as_bytes()[0] {
                    b'+' => 1,
                    b'-' => -1,
                    _ => 0,
                }),
                Label(e.before),
                Label(e.after),
                Cell::num(e.tip.into()),
                Cell::num(e.bip.into()),
                Cell::num(e.flip.into()),
                Label(path),
            ]);
        }
        (commits, lineage)
    }
    fn select(&self, tables: &Tables, args: &[&str]) -> Result<Self> {
        let mut keep = vec![true; self.rows.len()];
        for test in args.split(|&t| t == "and") {
            let [a, op, b] = test else {
                return Err("expected field comparison".into());
            };
            let i = self.index(a)?;
            let (kind, constant, other) = if let Some((name, field)) = b.split_once('.') {
                let (k, x) = super::lookup(tables, name)?.one(field)?;
                (k, Some(x), None)
            } else if matches!(*b, "0_H" | "0_D") {
                (Token, Some(Label(b.to_string())), None)
            } else if let Ok(n) = b.parse::<i128>() {
                (Number, Some(Cell::num(n)), None)
            } else {
                let j = self.index(b)?;
                (self.columns[j].1, None, Some(j))
            };
            if kind != self.columns[i].1 {
                return Err(format!("incompatible fields {a} and {b}"));
            }
            if !matches!(*op, "==" | "!=") && !(kind == Number && matches!(*op, ">" | "<")) {
                return Err("invalid comparison".into());
            }
            for (ok, r) in keep.iter_mut().zip(&self.rows) {
                let l = &r[i];
                let rhs = match &constant {
                    Some(v) => v,
                    None => &r[other.unwrap()],
                };
                *ok &= match *op {
                    "==" => l == rhs,
                    "!=" => l != rhs,
                    ">" => l.value()?.compare(rhs.value()?)?.is_gt(),
                    _ => l.value()?.compare(rhs.value()?)?.is_lt(),
                };
            }
        }
        Ok(Self {
            columns: self.columns.clone(),
            rows: self
                .rows
                .iter()
                .zip(keep)
                .filter(|(_, ok)| *ok)
                .map(|(r, _)| r.clone())
                .collect(),
        })
    }
    fn first(&self, fields: &[&str]) -> Result<Self> {
        if fields.is_empty() || self.rows.is_empty() {
            return Err("unbound first on empty relation or empty order".into());
        }
        let mut sorted = self.rows.iter().collect::<Vec<_>>();
        for f in fields.iter().rev() {
            let i = self.index(f.strip_prefix('-').unwrap_or(f))?;
            if self.columns[i].1 == Id {
                return Err("opaque occurrence cannot select a representative".into());
            }
            if self.columns[i].1 == Number {
                for r in &sorted {
                    r[i].value()?.as_int()?;
                }
            }
            sorted.sort_by(|a, b| {
                let order = match (&a[i], &b[i]) {
                    (Scalar(x), Scalar(y)) => x.as_int().unwrap().cmp(&y.as_int().unwrap()),
                    (Label(x), Label(y)) => x.cmp(y),
                    _ => unreachable!(),
                };
                if f.starts_with('-') {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        let cols = self.indices(
            &fields
                .iter()
                .map(|s| s.strip_prefix('-').unwrap_or(s))
                .collect::<Vec<_>>(),
        )?;
        if sorted.len() > 1 && key(sorted[0], &cols) == key(sorted[1], &cols) {
            return Err("ambiguous first".into());
        }
        Ok(Self {
            columns: self.columns.clone(),
            rows: vec![sorted[0].clone()],
        })
    }
    // A matching relation tests existence. A link projects one uniquely
    // matching row. Neither multiplies the left occurrence by its witnesses.
    fn link(&self, kind: &str, right: &Self, args: &[&str]) -> Result<Self> {
        let split = args.iter().position(|&s| s == "take").unwrap_or(args.len());
        if (split == 0) != (kind == "cross")
            || (kind == "matching") != (split == args.len())
            || split + 1 == args.len()
        {
            return Err("expected keys and link fields".into());
        }
        let (mut left, mut refs) = (vec![], vec![]);
        for s in &args[..split] {
            let (a, b) = s.split_once('=').unwrap_or((s, s));
            let (i, j) = (self.index(a)?, right.index(b)?);
            if self.columns[i].1 != right.columns[j].1 {
                return Err("different link key types".into());
            }
            left.push(i);
            refs.push(j)
        }
        let mut dest = Self {
            columns: self.columns.clone(),
            rows: vec![],
        };
        let mut take = vec![];
        for s in args.iter().skip(split + 1) {
            let (name, field) = s.split_once('=').unwrap_or((s, s));
            let i = right.index(field)?;
            let ty = right.columns[i].1;
            if kind == "zeroLink" && ty != Number {
                return Err("only numeric folds admit zero extension".into());
            }
            dest.add(name, ty)?;
            take.push(i)
        }
        // Unlike an existence test or a singleton lookup, pairs preserves
        // each matching occurrence. Bound the Cartesian case before copying.
        if matches!(kind, "pairs" | "cross") {
            let mut groups = BTreeMap::new();
            for r in &right.rows {
                groups.entry(key(r, &refs)).or_insert_with(Vec::new).push(r);
            }
            let limit = 4_000_000 / dest.columns.len();
            for r in &self.rows {
                if let Some(matches) = groups.get(&key(r, &left)) {
                    if matches.len() > limit - dest.rows.len() {
                        return Err("pair observation budget exceeded".into());
                    }
                    for other in matches {
                        let mut row = r.clone();
                        row.extend(take.iter().map(|&i| other[i].clone()));
                        dest.rows.push(row);
                    }
                }
            }
            return Ok(dest);
        }
        let mut index = BTreeMap::new();
        for r in &right.rows {
            if index.insert(key(r, &refs), r).is_some() && kind != "matching" {
                return Err("ambiguous link".into());
            }
        }
        for r in &self.rows {
            let found = index.get(&key(r, &left));
            if found.is_none() && kind == "matching" {
                continue;
            }
            if found.is_none() && kind == "link" {
                return Err("missing link".into());
            }
            let mut row = r.clone();
            for &i in &take {
                row.push(found.map(|f| f[i].clone()).unwrap_or_else(|| Cell::num(0)))
            }
            dest.rows.push(row);
        }
        Ok(dest)
    }
    // Every member gets a membership bit, even for the empty and full cuts.
    // The subset index is local to one group. Duplicate sites are ambiguous.
    fn subsets(&self, keys: &[&str], cut: &str, inside: &str) -> Result<Self> {
        let (point, group) = keys.split_last().ok_or("subsets needs a site")?;
        let i = self.index(point)?;
        let groups = if group.is_empty() {
            vec![]
        } else {
            self.indices(group)?
        };
        if groups.contains(&i) {
            return Err("site also used as group key".into());
        }
        let mut partitions = BTreeMap::<Key, BTreeMap<String, &Row>>::new();
        for row in &self.rows {
            if partitions
                .entry(key(row, &groups))
                .or_default()
                .insert(row[i].to_string(), row)
                .is_some()
            {
                return Err("subsets require distinct sites within each group".into());
            }
        }
        if partitions.is_empty() {
            return Err("no sites for membership projection".into());
        }
        let mut t = Self {
            columns: self.columns.clone(),
            rows: vec![],
        };
        t.add(cut, Number)?;
        t.add(inside, Number)?;
        let budget = 4_000_000 / t.columns.len();
        for sites in partitions.into_values() {
            let n = sites.len();
            if n >= usize::BITS as usize || (1usize << n) > (budget - t.rows.len()) / n {
                return Err("subset observation budget exceeded".into());
            }
            for mask in 0..(1usize << n) {
                for (bit, row) in sites.values().enumerate() {
                    let mut next = (*row).clone();
                    next.push(Cell::num(mask as i128));
                    next.push(Cell::num(((mask >> bit) & 1) as i128));
                    t.rows.push(next)
                }
            }
        }
        Ok(t)
    }
    fn fold(&self, args: &[&str]) -> Result<Self> {
        let n = args
            .iter()
            .position(|s| matches!(*s, "count" | "sum"))
            .ok_or("expected count or sum")?;
        let by = self.indices(&args[..n])?;
        let mut dest = Self {
            columns: by.iter().map(|&i| self.columns[i].clone()).collect(),
            rows: vec![],
        };
        let mut aggs = vec![];
        let mut terms = &args[n..];
        while !terms.is_empty() {
            let (input, name, rest) = match terms {
                ["count", "as", name, rest @ ..] => (None, *name, rest),
                ["sum", field, "as", name, rest @ ..] => (Some(self.number(field)?), *name, rest),
                _ => return Err("expected count as N or sum field as N".into()),
            };
            dest.add(name, Number)?;
            aggs.push(input);
            terms = rest;
        }
        let mut groups = BTreeMap::new();
        for r in &self.rows {
            let row = groups.entry(key(r, &by)).or_insert_with(|| {
                let mut v: Row = by.iter().map(|&i| r[i].clone()).collect();
                v.resize(by.len() + aggs.len(), Cell::num(0));
                v
            });
            for (j, input) in aggs.iter().enumerate() {
                let v = match input {
                    None => Value::int(1),
                    Some(i) => r[*i].value()?.clone(),
                };
                let slot = &mut row[by.len() + j];
                *slot = Scalar(slot.value()?.plus(&v)?);
            }
        }
        dest.rows = groups.into_values().collect();
        Ok(dest)
    }
    fn mark(&self, field: &str, name: &str, pairs: &[&str]) -> Result<Self> {
        let i = self.index(field)?;
        let numeric = self.columns[i].1 == Number;
        if !numeric && self.columns[i].1 != Vertex {
            return Err("only a vertex may label this basis".into());
        }
        let mut marks = BTreeMap::new();
        let mut names = BTreeSet::new();
        for pair in pairs {
            let (v, s) = pair.split_once('=').ok_or("expected vertex=symbol")?;
            ident(s)?;
            let valid = if numeric {
                v.parse::<i128>().is_ok_and(|n| n.to_string() == v)
            } else {
                v.len() == 4 && v.bytes().all(|x| matches!(x, b'0' | b'1')) && !s.starts_with('v')
            };
            if !valid || marks.insert(v, s).is_some() || !names.insert(s) {
                return Err("basis must be injective, v reserved".into());
            }
        }
        let mut dest = self.clone();
        dest.add(name, Number)?;
        for row in &mut dest.rows {
            let v = row[i].to_string();
            if numeric && !marks.contains_key(v.as_str()) {
                return Err(format!("missing basis symbol for {v}"));
            }
            let default = format!("v{v}");
            let s = marks.get(v.as_str()).copied().unwrap_or(&default);
            row.push(Scalar(Value::symbol(s)));
        }
        Ok(dest)
    }
    fn vars(&self, row: &Row) -> BTreeMap<String, Value> {
        self.columns
            .iter()
            .zip(row)
            .filter_map(|((s, _), v)| match v {
                Scalar(n) => Some((s.clone(), n.clone())),
                _ => None,
            })
            .collect()
    }
    fn environment(&self, row: &Row, outer: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
        let mut vars = self.vars(row);
        for (k, v) in outer {
            if !self.columns.iter().any(|(col, _)| col == k) {
                vars.insert(k.clone(), v.clone());
            }
        }
        vars
    }
    pub fn check(&self, claim: &str) -> Result<()> {
        self.check_with(claim, &BTreeMap::new())
    }
    pub fn check_with(&self, claim: &str, outer: &BTreeMap<String, Value>) -> Result<()> {
        if self.rows.is_empty() {
            return Err("no rows to check".into());
        }
        for (i, row) in self.rows.iter().enumerate() {
            if !expr::check(claim, &self.environment(row, outer))? {
                return Err(format!("failed relation check at row {}: {}", i + 1, claim));
            }
        }
        Ok(())
    }
    pub fn derive(&self, tables: &Tables, args: &[&str]) -> Result<Self> {
        self.derive_with(tables, args, &BTreeMap::new())
    }
    pub fn derive_with(
        &self,
        tables: &Tables,
        args: &[&str],
        outer: &BTreeMap<String, Value>,
    ) -> Result<Self> {
        match args {
            ["where", rest @ ..] => self.select(tables, rest),
            ["cross", name, "take", ..] => {
                self.link("cross", super::lookup(tables, name)?, &args[2..])
            }
            ["subsets", "by", keys @ .., "as", cut, inside] => self.subsets(keys, cut, inside),
            ["first", rest @ ..] => self.first(rest),
            [kind @ ("link" | "zeroLink" | "matching" | "pairs"), name, "on", rest @ ..] => {
                self.link(kind, super::lookup(tables, name)?, rest)
            }
            ["fold", "by", rest @ ..] => self.fold(rest),
            ["mark", field, "as", name, rest @ ..] => self.mark(field, name, rest),
            ["calc", name, "=", terms @ ..] if !terms.is_empty() => {
                let mut dest = self.clone();
                dest.add(name, Number)?;
                let expression = terms.join(" ");
                if self.rows.is_empty() {
                    return Err("unbound calculation on empty support".into());
                }
                for r in &mut dest.rows {
                    let vars = self.environment(r, outer);
                    r.push(Scalar(expr::eval(&expression, &vars)?));
                }
                Ok(dest)
            }
            _ => Err("unknown relation or incomplete operands".into()),
        }
    }
}
