//! Post-commit scope for the native reader. Only "scope" can name an
//! execution. An immutable event relation is the whole input to the folds.
pub(crate) mod measures05;
pub(crate) mod returns05;
pub(crate) mod studies;
pub(crate) mod transport;
mod atlas;
mod audit;
mod chart;
mod expr;
pub(crate) mod derive;
mod incidence;
mod movement;
pub(crate) mod delivered;
mod paper;
pub(crate) mod ports;
mod relation;
pub(crate) mod retained;
mod tree;

use expr::Value;
use relation::{ident, key, Cell, Kind, Table};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

type Result<T> = std::result::Result<T, String>;
type Tables = BTreeMap<String, Table>;

fn lookup<'a>(tables: &'a Tables, name: &str) -> Result<&'a Table> {
    tables
        .get(name)
        .ok_or_else(|| format!("unknown relation {name}"))
}

struct Reader<'a> {
    source: &'a str,
    tables: Tables,
    facts: BTreeMap<String, Value>,
    studied: BTreeSet<String>,
    evidence: String,
    cells: usize,
}
impl Reader<'_> {
    fn bind(&mut self, name: &str, t: Table, definition: &str) -> Result<()> {
        ident(name)?;
        if matches!(
            name,
            "binding"
                | "audit"
                | "study"
                | "calc"
                | "check"
                | "witness"
                | "scope"
                | "fact"
                | "verified"
        ) {
            return Err(format!("reserved receipt name {name}"));
        }
        self.cells += t.rows.len() * t.columns.len();
        if self.cells > 4_000_000 || t.columns.len() > 64 {
            return Err("observation budget exceeded".into());
        }
        let fields = t
            .columns
            .iter()
            .map(|(name, kind)| format!("{name}:{kind:?}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.evidence, "binding\t{name}\t{fields}\t{definition}").unwrap();
        if self.tables.insert(name.into(), t).is_some() {
            return Err(format!("repeated relation {name}"));
        }
        Ok(())
    }
    fn read(&mut self, words: &[&str]) -> Result<()> {
        match words {
            ["relation", name, "=", input, op @ ..] => {
                let t = lookup(&self.tables, input)?.derive(&self.tables, op)?;
                self.bind(name, t, &words[3..].join(" "))
            }
            ["audit", name, "=", input, "by", test @ ..] => {
                let t =
                    audit::compare(name, lookup(&self.tables, input)?, test, &mut self.evidence)?;
                self.bind(name, t, &words[3..].join(" "))
            }
            ["fact", name, "=", args @ ..] => {
                ident(name)?;
                let value = match args {
                    ["count", input] => Value::int(lookup(&self.tables, input)?.rows.len() as i128),
                    [reference] => {
                        let (input, field) =
                            reference.split_once('.').ok_or("expected relation.field")?;
                        lookup(&self.tables, input)?.one(field)?.1.value()?.clone()
                    }
                    _ => return Err("expected count or singleton".into()),
                };
                value.as_int()?;
                writeln!(
                    self.evidence,
                    "binding\t@{name}\tInteger\t{}",
                    args.join(" ")
                )
                .unwrap();
                writeln!(self.evidence, "fact\t{name}\t{value}").unwrap();
                if self.facts.insert(name.to_string(), value).is_some() {
                    return Err(format!("duplicate binding {name}"));
                }
                Ok(())
            }
            ["check", name, terms @ ..] => {
                let t = lookup(&self.tables, name)?;
                let claim = terms.join(" ");
                t.check(&claim)?;
                writeln!(self.evidence, "verified\t{name}\t{}\t{claim}", t.rows.len()).unwrap();
                Ok(())
            }
            ["observe", name, fields @ ..] => {
                let t = lookup(&self.tables, name)?;
                let cols = t.indices(fields)?;
                for r in &t.rows {
                    writeln!(self.evidence, "{name}\t{}", key(r, &cols).join("\t")).unwrap();
                }
                Ok(())
            }
            ["study", name] => {
                if !self.studied.insert(name.to_string()) {
                    return Err(format!("study repeated {name}"));
                }
                self.evidence
                    .push_str(&paper::study(self.source, name, &self.facts)?);
                Ok(())
            }
            _ => Err("expected relation, fact, check, study, observe or audit".into()),
        }
    }
}
fn lines(plan: &str) -> impl Iterator<Item = (usize, &str)> {
    plan.lines()
        .enumerate()
        .map(|(i, s)| (i + 1, s.trim()))
        .filter(|(_, s)| !s.is_empty() && !s.starts_with("//"))
}
fn project(source: &str, plan: &str, log: &str, horizon: usize) -> Result<String> {
    let events = tree::validate(log, horizon)?;
    project_events(source, plan, events, horizon)
}

// Both paths use this same projection after their structural checks.
fn project_events(
    source: &str,
    plan: &str,
    events: Vec<tree::Event>,
    horizon: usize,
) -> Result<String> {
    Ok(evaluate(source, plan, events, horizon)?.evidence)
}

fn evaluate<'a>(
    source: &'a str,
    plan: &str,
    events: Vec<tree::Event>,
    horizon: usize,
) -> Result<Reader<'a>> {
    let n = events.len();
    let (commits, lineage) = Table::native(events);
    let mut window = Table::with(&[("end", Kind::Number)]);
    window.rows.push(vec![Cell::num(horizon as i128)]);
    let mut reader = Reader {
        source,
        tables: Tables::new(),
        facts: BTreeMap::new(),
        studied: BTreeSet::new(),
        evidence: format!(
            "scope\t{}\t{horizon}\t{n}\n",
            lines(plan)
                .next()
                .and_then(|(_, h)| h.split_whitespace().nth(1))
                .ok_or("missing scope")?
        ),
        cells: 0,
    };
    reader.bind("events", commits, "committed scope")?;
    reader.bind("ancestry", lineage, "events id parent reflexive closure")?;
    reader.bind("window", window, "declared horizon")?;
    let mut closed = false;
    for (i, line) in lines(plan).skip(1) {
        if closed || i > 512 || line.len() > 4096 {
            return Err(format!("line {i}: trailing material or source limit"));
        }
        if line == "end" {
            closed = true;
            continue;
        }
        let words = line.split_ascii_whitespace().collect::<Vec<_>>();
        reader
            .read(&words)
            .map_err(|e| format!("read line {i} ({line}): {e}"))?;
        if reader.evidence.len() > 32 * 1024 * 1024 {
            return Err("receipt limit".into());
        }
    }
    if !closed {
        return Err("unclosed scope".into());
    }
    Ok(reader)
}
pub(crate) fn charted(source: &str, plan: &str, view: &str) -> Result<(String, String)> {
    atlas::validate_plan(plan)?;
    let program = paper::scene(source, retained::scope(plan)?)?;
    let (log, end) = super::scene::committed(&program)?;
    chart_log(source, plan, view, &log, end)
}

pub(crate) fn chart_log(
    source: &str, plan: &str, view: &str, log: &str, end: usize,
) -> Result<(String, String)> {
    atlas::validate_plan(plan)?;
    atlas::render(
        evaluate(source, plan, tree::validate(log, end)?, end)?,
        view,
    )
}
pub(super) fn run(source: &str, plan: &str) -> Result<String> {
    let program = paper::scene(source, retained::scope(plan)?)?;
    let (log, end) = super::scene::committed(&program)?;
    project(source, plan, &log, end)
}
#[cfg(test)]
mod tests;
