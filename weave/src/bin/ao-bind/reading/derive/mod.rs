//! Equation readings. The environment contains only previously observed
//! tables, named scalar givens, formal indeterminates and ordered products.
//! There are no effects on a carrier, no implicit solve and no type erasure
//! from a certificate into an integer.
mod inputs;
use super::{expr, ident, lookup, studies, Cell, Kind, Reader, Result, Tables, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
    rc::Rc,
};

type ScalarMap = BTreeMap<String, Value>;
type Facts = BTreeMap<String, i128>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Term {
    Scalar(Value),
    Label(Kind, String),
    Product(String, Vec<Rc<Term>>),
}

impl Term {
    fn display(&self) -> Result<String> {
        fn walk(t: &Term, out: &mut String, depth: usize) -> Result<()> {
            if depth > 40 || out.len() > 16384 {
                return Err("structured output limit".into());
            }
            match t {
                Term::Scalar(n) => write!(out, "{n}").unwrap(),
                Term::Label(k, n) => write!(out, "{k:?}[{n}]").unwrap(),
                Term::Product(tag, args) => {
                    write!(out, "{tag}(").unwrap();
                    for (i, each) in args.iter().enumerate() {
                        if i != 0 {
                            out.push_str(", ")
                        }
                        walk(each, out, depth + 1)?;
                    }
                    out.push(')');
                }
            }
            Ok(())
        }
        let mut out = String::new();
        walk(self, &mut out, 0)?;
        if out.len() > 16384 {
            return Err("term too large".into());
        }
        Ok(out)
    }
}

pub(crate) struct Reading {
    pub scope: String,
    pub id: String,
    pub basis: String,
    pub name: String,
    pub premise: String,
    pub limit: String,
    pub code: String,
    pub results: Vec<(String, String)>,
    pub checks: usize,
    pub uses: BTreeSet<String>,
    pub sources: BTreeSet<String>,
}

pub(crate) struct Inputs<'a> {
    tables: Tables,
    facts: &'a Facts,
    declared: BTreeMap<String, String>,
}
impl<'a> Inputs<'a> {
    /// An isolated document reader. A column names an identifier or an exact count.
    /// No scene, study or carrier input is available on this boundary.
    pub(crate) fn document(facts: &'a Facts) -> Self {
        Self {
            tables: Tables::new(),
            facts,
            declared: BTreeMap::new(),
        }
    }
    pub(crate) fn ledger(
        &mut self,
        name: &str,
        labels: &[&str],
        numbers: &[&str],
        rows: Vec<Vec<String>>,
    ) -> Result<()> {
        let spec = labels
            .iter()
            .map(|&k| (k, Kind::Channel))
            .chain(numbers.iter().map(|&k| (k, Kind::Number)))
            .collect::<Vec<_>>();
        let data = inputs::table(&spec, rows, name)?;
        if self.tables.insert(name.to_owned(), data).is_some() {
            return Err(format!("duplicate manuscript ledger {name}"));
        }
        Ok(())
    }
    pub(crate) fn new(dir: &Path, end: usize, facts: &'a Facts, receipts: &str) -> Result<Self> {
        let mut declared = BTreeMap::new();
        for row in receipts.lines().filter(|x| x.starts_with("given\t")) {
            let cols = row.split('\t').collect::<Vec<_>>();
            let ["given", study, key, value, _] = cols[..] else {
                return Err("bad given record".into());
            };
            if declared
                .insert(format!("{study}.{key}"), value.to_owned())
                .is_some()
            {
                return Err("ambiguous study premise".into());
            }
        }
        Ok(Self {
            tables: inputs::bind(dir, end)?,
            facts,
            declared,
        })
    }
}

struct Scope<'a> {
    input: &'a Inputs<'a>,
    reader: Reader<'a>,
    terms: BTreeMap<String, Rc<Term>>,
    values: ScalarMap,
    origins: BTreeMap<String, String>,
    relations: BTreeMap<String, String>,
}
fn meta<'a>(lines: &mut impl Iterator<Item = &'a str>, key: &str) -> Result<String> {
    let line = lines.next().ok_or("incomplete header")?;
    let raw = line
        .strip_prefix(key)
        .and_then(|s| s.strip_prefix(" \""))
        .and_then(|s| s.strip_suffix('"'))
        .filter(|s| !s.trim().is_empty() && !s.contains('"'))
        .ok_or_else(|| format!("expected {key} and one quoted string"))?;
    Ok(raw.into())
}
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|x| !x.is_empty())
}
impl Scope<'_> {
    fn term(&self, name: &str) -> Result<&Rc<Term>> {
        self.terms
            .get(name)
            .ok_or_else(|| format!("unknown term {name}"))
    }
    fn insert(&mut self, name: &str, t: Term, id: &str) -> Result<String> {
        ident(name)?;
        if self.terms.contains_key(name) {
            return Err(format!("redefined {name}"));
        }
        let text = t.display()?;
        if let Term::Scalar(value) = &t {
            self.values.insert(name.into(), value.clone());
        }
        self.terms.insert(name.into(), Rc::new(t));
        self.origins.insert(name.into(), id.into());
        Ok(text)
    }
    fn product(&self, expr: &str) -> Result<Term> {
        let (tag, inside) = expr.split_once('(').ok_or("expected Type(parts)")?;
        ident(tag)?;
        if inside == ")" {
            return Ok(Term::Product(tag.into(), vec![]));
        }
        let args = inside
            .strip_suffix(')')
            .ok_or("expected closing )")?
            .split(',')
            .map(|n| self.term(n.trim()).cloned())
            .collect::<Result<Vec<_>>>()?;
        if !(1..=64).contains(&args.len()) {
            return Err("product arity".into());
        }
        Ok(Term::Product(tag.into(), args))
    }
    fn reference(&self, path: &str) -> Result<Term> {
        let (name, col) = path.split_once('.').ok_or("expected table.column")?;
        let (k, v) = lookup(&self.reader.tables, name)?.one(col)?;
        Ok(match v {
            Cell::Scalar(n) => Term::Scalar(n),
            Cell::Label(s) => Term::Label(k, s),
        })
    }
    fn require(&self, tests: &[&str]) -> Result<()> {
        let [lhs, op, rhs] = tests else {
            return Err("expected name == name or name != name".into());
        };
        let same = self.term(lhs)? == self.term(rhs)?;
        if !matches!((*op, same), ("==", true) | ("!=", false)) {
            return Err("failed structural comparison".into());
        }
        Ok(())
    }
    fn scalar_refs(&self, expr: &str) -> ScalarMap {
        // Only referenced names enter a row environment. Columns shadow
        // the outer value of the same name, including structural columns.
        words(expr)
            .filter_map(|key| self.values.get(key).map(|v| (key.into(), v.clone())))
            .collect()
    }
    fn step(&mut self, d: &mut Reading, line: &str) -> Result<String> {
        let (op, rest) = line.split_once(' ').ok_or("missing operands")?;
        let args = rest.split_ascii_whitespace().collect::<Vec<_>>();
        let id = &d.id;
        let assignment = || {
            rest.split_once(" = ")
                .ok_or_else(|| "expected binding".to_string())
        };
        let mut prior = |name: &str, is_table: bool| {
            if let Some(origin) = if is_table {
                self.relations.get(name)
            } else {
                self.origins.get(name)
            } {
                if origin != id {
                    d.uses.insert(origin.clone());
                }
            } else if is_table && self.input.tables.contains_key(name) {
                d.sources.insert(name.to_owned());
            }
        };
        // Track read dependencies separately from the observer's execution.
        let rhs = rest.split_once(" = ").map_or(rest, |(_, rhs)| rhs);
        match op {
            "symbol" | "empty" => {}
            "given" => {
                if let Some(source) = rhs.strip_prefix('@') {
                    d.sources.insert(format!("@{source}"));
                }
            }
            "relation" | "fact" | "pick" | "verify" | "observe" => {
                let fields = rhs.split_whitespace().collect::<Vec<_>>();
                if let Some(first) = fields.first() {
                    prior(first.split('.').next().unwrap(), true);
                }
                if let ["count", input] = fields[..] {
                    prior(input, true);
                }
                if let [_, "pairs" | "matching" | "link" | "zeroLink" | "cross", input, ..] =
                    fields[..]
                {
                    prior(input, true);
                }
                for piece in &fields {
                    if let Some((name, _)) = piece.split_once('.') {
                        prior(name, true);
                    }
                }
                if let [name, "calc", _, "=", ..] = fields[..] {
                    let t = lookup(&self.reader.tables, name)?;
                    for name in words(&fields[4..].join(" ")) {
                        if t.index(name).is_err() {
                            prior(name, false)
                        }
                    }
                } else if op == "verify" && !fields.is_empty() {
                    let t = lookup(&self.reader.tables, fields[0])?;
                    for name in words(&fields[1..].join(" ")) {
                        if t.index(name).is_err() {
                            prior(name, false)
                        }
                    }
                }
            }
            _ => {
                for name in words(rhs) {
                    prior(name, false)
                }
            }
        }
        match op {
            "empty" => {
                let [name, fields @ ..] = args.as_slice() else {
                    return Err("expected relation name".into());
                };
                if !(1..=64).contains(&fields.len()) {
                    return Err("expected empty relation schema".into());
                }
                let mut table = super::Table::default();
                for field in fields {
                    let (column, kind) = field.split_once(':').ok_or("expected field:Kind")?;
                    let ty = match kind {
                        "Vertex" => Kind::Vertex,
                        "Token" => Kind::Token,
                        "Channel" => Kind::Channel,
                        "Path" => Kind::Path,
                        "Id" => Kind::Id,
                        "Number" => Kind::Number,
                        _ => return Err("unknown column kind".into()),
                    };
                    table.add(column, ty)?;
                }
                self.reader.bind(name, table, line)?;
                self.relations.insert(name.to_string(), id.clone());
                Ok("0 rows".into())
            }
            "symbol" if !args.is_empty() => {
                for key in &args {
                    self.insert(key, Term::Scalar(Value::symbol(key)), id)?;
                }
                Ok(format!("formal {}", args.join(", ")))
            }
            "given" => {
                let (left, value) = assignment()?;
                let (key, domain) = left
                    .split_once(" as ")
                    .map_or((left, None), |(n, d)| (n, Some(d)));
                let val = if let Some(name) = value.strip_prefix('@').filter(|s| s.contains('.')) {
                    if domain.is_some() {
                        return Err("typed premise reference".into());
                    }
                    let data = self
                        .input
                        .declared
                        .get(name)
                        .ok_or_else(|| format!("missing study premise {name}"))?;
                    let kind = (!data.starts_with('{')).then_some("rational");
                    studies::given(data, kind, false, self.input.facts)?
                } else {
                    studies::given(value, domain, false, self.input.facts)?
                };
                self.insert(key, Term::Scalar(val), id)
            }
            "record" | "part" | "arity" | "pick" | "calc" | "fact" | "without" | "select" => {
                let (key, value) = assignment()?;
                let t = match op {
                    "record" => self.product(value)?,
                    "pick" => self.reference(value)?,
                    "fact" => {
                        if let Some(input) = value.strip_prefix("count ") {
                            Term::Scalar(Value::int(
                                lookup(&self.reader.tables, input)?.rows.len() as i128
                            ))
                        } else {
                            let Term::Scalar(number) = self.reference(value)? else {
                                return Err("use pick for opaque identity".into());
                            };
                            number.as_int()?;
                            Term::Scalar(number)
                        }
                    }
                    "part" => {
                        let (root, s) = value.split_once('.').ok_or("expected name.index")?;
                        let index = s
                            .parse::<usize>()
                            .map_err(|_| "product index")?
                            .checked_sub(1)
                            .ok_or("positions begin at 1")?;
                        let Term::Product(_, fields) = self.term(root)?.as_ref() else {
                            return Err("expected a record".into());
                        };
                        fields
                            .get(index)
                            .ok_or("part outside product")?
                            .as_ref()
                            .clone()
                    }
                    "select" => {
                        let (root, flags) = value
                            .split_once(" by ")
                            .ok_or("expected family by membership names")?;
                        let Term::Product(tag, children) = self.term(root)?.as_ref() else {
                            return Err("expected family".into());
                        };
                        let flags = flags.split_whitespace().collect::<Vec<_>>();
                        if children.len() != flags.len() {
                            return Err("one membership per family member".into());
                        }
                        let mut selected = Vec::new();
                        for (child, key) in children.iter().zip(flags) {
                            match self.values.get(key).ok_or("unbound membership")?.as_int()? {
                                0 => (),
                                1 => selected.push(child.clone()),
                                _ => return Err("membership must be binary".into()),
                            }
                        }
                        Term::Product(tag.clone(), selected)
                    }
                    "without" => {
                        // Delete exactly one structural member. A missing or
                        // ambiguous lineage cannot quietly become a zero.
                        let (root, member) = value
                            .split_once(" except ")
                            .ok_or("expected family except member")?;
                        let Term::Product(tag, children) = self.term(root)?.as_ref() else {
                            return Err("expected family".into());
                        };
                        let removed = self.term(member)?;
                        let kept = children
                            .iter()
                            .filter(|x| *x != removed)
                            .cloned()
                            .collect::<Vec<_>>();
                        if kept.len() + 1 != children.len() {
                            return Err("removal requires one matching member".into());
                        }
                        Term::Product(tag.clone(), kept)
                    }
                    "arity" => {
                        let Term::Product(_, fields) = self.term(value)?.as_ref() else {
                            return Err("arity needs a record".into());
                        };
                        Term::Scalar(Value::int(fields.len() as i128))
                    }
                    _ => Term::Scalar(expr::eval(value, &self.values)?),
                };
                self.insert(key, t, id)
            }
            "check" | "require" => {
                if op == "check" {
                    if !expr::check(rest, &self.values)? {
                        return Err("failed equality or bound".into());
                    }
                } else {
                    self.require(&args)?;
                }
                d.checks += 1;
                Ok("pass".into())
            }
            "relation" => {
                let [name, "=", input, ops @ ..] = args.as_slice() else {
                    return Err("expected relation target = source operation".into());
                };
                let outer = if let ["calc", _, "=", expr @ ..] = ops {
                    self.scalar_refs(&expr.join(" "))
                } else {
                    ScalarMap::new()
                };
                let table = lookup(&self.reader.tables, input)?.derive_with(
                    &self.reader.tables,
                    ops,
                    &outer,
                )?;
                let n = table.rows.len();
                self.reader.bind(name, table, &args[2..].join(" "))?;
                self.relations.insert(name.to_string(), id.clone());
                Ok(format!("{n} rows"))
            }
            "verify" => {
                let (name, claim) = rest.split_once(' ').ok_or("expected table and check")?;
                let table = lookup(&self.reader.tables, name)?;
                table.check_with(claim, &self.scalar_refs(claim))?;
                d.checks += 1;
                Ok(format!("pass · {} rows", table.rows.len()))
            }
            "observe" => {
                let [name, fields @ ..] = args.as_slice() else {
                    return Err("expected a table".into());
                };
                let table = lookup(&self.reader.tables, name)?;
                let cols = table.indices(fields)?;
                let mut out = String::new();
                for row in &table.rows {
                    let values = super::key(row, &cols);
                    writeln!(out, "{}", values.join("  ")).unwrap();
                    if out.len() > 1_048_576 {
                        return Err("observation limit".into());
                    }
                }
                Ok(if out.is_empty() {
                    "empty".into()
                } else {
                    out.trim_end().to_owned()
                })
            }
            _ => Err("unexpected reading statement".into()),
        }
    }
}

pub(crate) fn execute(input: &Inputs<'_>, scope: &str, plan: &str) -> Result<Vec<Reading>> {
    if plan.len() > 524288
        || !plan.ends_with('\n')
        || plan.contains(['\t', '\r'])
        || plan.lines().any(|l| l.len() > 2048)
    {
        return Err("plan encoding or size".into());
    }
    let mut s = Scope {
        input,
        reader: Reader {
            source: "",
            tables: input.tables.clone(),
            facts: BTreeMap::new(),
            studied: BTreeSet::new(),
            evidence: String::new(),
            cells: 0,
        },
        origins: BTreeMap::new(),
        relations: BTreeMap::new(),
        terms: BTreeMap::new(),
        values: BTreeMap::new(),
    };
    let mut declarations = vec![];
    let mut seen = BTreeSet::new();
    let mut grounded = BTreeSet::<String>::new();
    let mut rows = plan
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"));
    if rows.next() != Some(format!("scope {scope}").as_str()) {
        return Err(format!("expected scope {scope}"));
    }
    while let Some(line) = rows.next() {
        if line == "end" {
            if declarations.is_empty() || rows.next().is_some() {
                return Err("empty scope or trailing material".into());
            }
            return Ok(declarations);
        }
        let (id, basis) = line
            .strip_prefix("derive <")
            .and_then(|s| s.split_once("> as "))
            .ok_or_else(|| format!("expected derive, found {line}"))?;
        if id.is_empty() || !seen.insert(id) {
            return Err(format!("empty or repeated equation {id}"));
        }
        if !matches!(
            basis,
            "definition" | "native" | "identity" | "conditional" | "model"
        ) {
            return Err(format!("unknown basis {basis}"));
        }
        let mut d = Reading {
            scope: scope.into(),
            id: id.into(),
            basis: basis.into(),
            name: meta(&mut rows, "name")?,
            premise: meta(&mut rows, "premise")?,
            limit: meta(&mut rows, "limit")?,
            code: String::new(),
            results: vec![],
            checks: 0,
            uses: BTreeSet::new(),
            sources: BTreeSet::new(),
        };
        writeln!(
            d.code,
            "{line}\n  name \"{}\"\n  premise \"{}\"\n  limit \"{}\"",
            d.name, d.premise, d.limit
        )
        .unwrap();
        loop {
            let stmt = rows
                .next()
                .ok_or_else(|| format!("unclosed reading {id}"))?;
            if stmt == "end" {
                break;
            }
            let result = s
                .step(&mut d, stmt)
                .map_err(|e| format!("{scope} {id} at '{stmt}': {e}"))?;
            d.results.push((stmt.into(), result));
            writeln!(d.code, "  {stmt}").unwrap();
        }
        d.code.push_str("end\n");
        if d.checks == 0
            || !d.results.iter().any(|(s, _)| {
                s.starts_with("relation ")
                    || s.starts_with("calc ")
                    || s.starts_with("record ")
                    || s.starts_with("part ")
                    || s.starts_with("fact ")
                    || s.starts_with("pick ")
            })
        {
            return Err(format!("{id} lacks construction or check"));
        }
        // Reachability is necessary for a native claim. It does not certify the
        // choice of model, or turn a given into a measured effect.
        if d.sources.iter().any(|name| !name.contains('.'))
            || d.uses.iter().any(|k| grounded.contains(k))
        {
            grounded.insert(d.id.clone());
        } else if basis == "native" {
            return Err(format!("{id} lacks a native observation"));
        }
        declarations.push(d);
    }
    Err(format!("missing end of {scope}"))
}

/// A standalone derivation receives no scene, fact sheet or prior study.
/// It may introduce formal terms and finite premises explicitly.
pub(crate) fn standalone(source: &str) -> Result<String> {
    let name = source
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty() && !s.starts_with("//"))
        .and_then(|s| s.strip_prefix("scope "))
        .ok_or("expected scope")?;
    ident(name)?;
    let facts = Facts::new();
    let blank = Inputs {
        tables: Tables::new(),
        facts: &facts,
        declared: BTreeMap::new(),
    };
    let mut log = String::from("equation\tstep\toperation\tvalue\n");
    for reading in execute(&blank, name, source)? {
        reading.append_steps(&mut log);
    }
    Ok(log)
}
impl Reading {
    pub(crate) fn append_steps(&self, log: &mut String) {
        for (n, (expr, value)) in self.results.iter().enumerate() {
            writeln!(
                log,
                "{}\t{}\t{}\t{}",
                self.id,
                n + 1,
                expr,
                value.replace('\n', "\\n")
            )
            .unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Table;
    use super::*;
    fn read(code: &str, basis: &str) -> Result<Vec<Reading>> {
        let mut events = Table::with(&[
            ("id", Kind::Id),
            ("vertex", Kind::Vertex),
            ("n", Kind::Number),
        ]);
        events.rows.push(vec![
            Cell::Label("0001".into()),
            Cell::Label("0001".into()),
            Cell::num(1),
        ]);
        let mut sample = Table::with(&[("n", Kind::Number)]);
        sample.rows = vec![vec![Cell::num(0)], vec![Cell::num(1)]];
        let facts = Facts::new();
        let input = Inputs {
            tables: Tables::from([("events".into(), events), ("sample".into(), sample)]),
            facts: &facts,
            declared: BTreeMap::new(),
        };
        let plan=format!("scope example\nderive <sample> as {basis}\nname \"Read\"\npremise \"Finite\"\nlimit \"Test\"\n{code}\nend\nend\n");
        execute(&input, "example", &plan)
    }
    #[test]
    fn no_observer_can_seed_an_empty_scope() {
        let closure="scope free\nderive <first> as definition\nname \"Test\"\npremise \"None\"\nlimit \"Finite\"\nempty world vertex:Vertex\nrelation pairs = world cross world take end=vertex\nfact n = count pairs\ncheck n == 0\nend\nend\n";
        let log = standalone(closure).unwrap();
        assert!(log.contains("count pairs\t0\n"));
        for (from, to) in [
            ("world cross", "events cross"),
            ("vertex:Vertex", "vertex:Unknown"),
            ("vertex:Vertex", "vertex:Vertex vertex:Vertex"),
            ("fact n = count pairs", "given n = @kernelTotal"),
            ("fact n = count pairs", "given n = @memoryIncidence.total"),
            ("fact n = count pairs", "pick n = world.vertex"),
        ] {
            assert!(standalone(&closure.replace(from, to)).is_err(), "{to}");
        }
    }
    #[test]
    fn constructor_with_no_fields_has_no_projectable_part() {
        let code = "record u = Null()\narity n = u\ncheck n == 0";
        assert!(read(code, "definition").is_ok());
        rejects(&format!("{code}\npart hidden = u.1"), "outside product");
        rejects(
            &format!("{code}\nrecord v = Zero()\nrequire v == u"),
            "structural comparison",
        );
    }
    #[test]
    fn cross_preserves_multiplicity_and_kinds() {
        let code="relation b = sample cross sample take m=n\nfact pairs = count b\ncheck pairs == 4\nrelation same = b where n == m\nfact diagonal = count same\ncheck diagonal == 2";
        assert!(read(code, "native").is_ok());
        rejects(&code.replace("m=n", "n=n"), "duplicate field");
        rejects(
            "relation b = sample cross events take alt=id\nrelation x = b where n == alt",
            "incompatible fields",
        );
    }
    #[test]
    fn where_preserves_the_sign_of_a_fraction() {
        let code="relation s = sample calc value = (2*n - 1)/3\nrelation neg = s where value < 0\nrelation pos = s where value > 0\npick x = neg.value\npick y = pos.value\ncheck x == -1/3\ncheck y == 1/3";
        assert!(read(code, "native").is_ok());
        assert!(read(
            &code.replace(
                "relation s = sample calc value = (2*n - 1)/3",
                "symbol q\nrelation s = sample calc value = q*n"
            ),
            "native"
        )
        .is_err());
    }
    #[test]
    fn subsets_are_complete_grouped_and_order_independent() {
        let mut t = Table::with(&[("k", Kind::Number), ("v", Kind::Number)]);
        t.rows = vec![
            vec![Cell::num(1), Cell::num(3)],
            vec![Cell::num(1), Cell::num(2)],
            vec![Cell::num(2), Cell::num(3)],
        ];
        let family = |t: &Table| {
            t.derive(
                &Tables::new(),
                &["subsets", "by", "k", "v", "as", "cut", "inside"],
            )
        };
        let rows = family(&t).unwrap().rows;
        assert_eq!(rows.len(), 10);
        let bits = rows
            .iter()
            .map(|r| r[3].value().unwrap().as_int().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(bits, [0, 0, 1, 0, 0, 1, 1, 1, 0, 1]);
        t.rows.reverse();
        assert_eq!(rows, family(&t).unwrap().rows);
        t.rows.push(t.rows[0].clone());
        assert!(family(&t).is_err());
        t.rows.clear();
        assert!(family(&t).is_err());
        t.rows = (0..99).map(|i| vec![Cell::num(0), Cell::num(i)]).collect();
        assert!(family(&t).is_err());
    }
    fn rejects(code: &str, clue: &str) {
        let err = read(code, "conditional")
            .err()
            .expect("accepted bad reading");
        assert!(err.contains(clue), "{err}");
    }
    #[test]
    fn occurrence_is_neither_a_vertex_nor_an_integer() {
        let code = "pick a = events.id\npick b = events.vertex\nrequire a != b";
        assert!(read(code, "native").is_ok());
        rejects(&format!("{code}\nrequire a == b"), "structural comparison");
        rejects("fact a = events.id\ncheck a == 1", "opaque identity");
        assert!(read(&format!("{code}\ncalc lost = a + 1"), "native").is_err());
    }
    #[test]
    fn remove_one_by_structural_identity() {
        let code="pick a = events.id\npick b = events.vertex\nrecord family = Pair(a, b)\nwithout tail = family except a\npart left = tail.1\nrequire left == b";
        assert!(read(code, "native").is_ok());
        rejects(
            &code.replace("Pair(a, b)", "Pair(a, a)"),
            "one matching member",
        );
        rejects(
            &code.replace("Pair(a, b)", "Pair(b, b)"),
            "one matching member",
        );
        rejects(&code.replace("tail.1", "tail.2"), "outside product");
        rejects(&code.replace("tail.1", "tail.0"), "begin at 1");
    }
    #[test]
    fn membership_retains_repetition_and_allows_empty_support() {
        let code="calc yes = 1\ncalc no = 0\nrecord family = Pair(yes,yes)\nselect all = family by yes yes\nselect empty = family by no no\narity n = empty\ncheck n == 0\nrequire all == family";
        assert!(read(code, "conditional").is_ok());
        rejects(&code.replace("by yes yes", "by yes"), "one membership");
        rejects(&code.replace("yes = 1", "yes = 2"), "binary");
        rejects(
            &code.replace("by yes yes", "by unknown yes"),
            "unbound membership",
        );
    }
    #[test]
    fn checked_integral_cycle_and_formal_cancellation() {
        let code="symbol t\ncalc k = mod(-9,4)\ncalc x = div(-9,4)\ncheck x*4+k == -9\ncheck k == 3\ncheck abs(x) == k\ncheck eq((t+1)^2,t*t+2*t+1) == 1";
        assert!(read(code, "identity").is_ok());
        for bad in ["div(-9,0)", "mod(1,-4)", "div(1/2,2)", "mod(t,2)"] {
            assert!(read(&code.replace("div(-9,4)", bad), "identity").is_err());
        }
    }
    #[test]
    fn basis_is_explicit_and_injective() {
        let code="relation labels = sample mark n as weight 0=A 1=B\nfact n = count labels\ncheck n == 2";
        assert!(read(code, "native").is_ok());
        rejects(&code.replace(" 1=B", ""), "missing basis symbol");
        for bad in ["0=A 1=A", "0=A 0=B", "00=A 1=B"] {
            assert!(read(&code.replace("0=A 1=B", bad), "native").is_err());
        }
    }
    #[test]
    fn row_columns_mask_outer_bindings() {
        let code="calc n = 9\ncalc bias = 2\nrelation shifted = sample calc y = n + bias\nverify shifted y == n + 2\nverify shifted y <= 3";
        assert!(read(code, "native").is_ok());
        rejects(&code.replace("y <= 3", "y < 3"), "failed relation check");
        assert!(read("calc id = 2\nverify events id == 2", "native").is_err());
    }
    #[test]
    fn reject_unchecked_unobserved_or_duplicate_claims() {
        rejects("calc a = 3", "lacks construction or check");
        rejects("check 1 == 1", "lacks construction or check");
        rejects("given t = @none.absent", "missing study premise");
        let base = "calc a = 3\ncheck a == 3";
        assert!(read(base, "native")
            .err()
            .unwrap()
            .contains("lacks a native observation"));
        rejects(
            &format!("{base}\nend\nderive <sample> as conditional"),
            "repeated equation",
        );
        rejects(&format!("{base}\ncalc a = 4"), "redefined");
    }
}
