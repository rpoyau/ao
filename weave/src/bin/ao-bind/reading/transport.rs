//! Apply the same oriented endpoint read used in the tesseract to the
//! manuscript's own named region/move declarations. One observer per cut.
use super::{incidence, lines, lookup, tree, Cell, Kind, Reader, Result, Table};
use crate::scene;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const PLAN: &str = include_str!("../../../../main/book/r05/transport.ao");

fn insert(t: &mut Table, region: &str, mask: u16) {
    for v in 0..16 {
        if mask & (1 << v) != 0 {
            t.rows.push(vec![
                Cell::Label(region.into()),
                Cell::Label(format!("{v:04b}")),
            ]);
        }
    }
}

pub(crate) fn read(
    source: &str,
    log: &str,
    cut: usize,
    facts: &BTreeMap<String, i128>,
) -> Result<String> {
    project(source, log, cut, facts, PLAN)
}

fn project(
    source: &str,
    log: &str,
    cut: usize,
    facts: &BTreeMap<String, i128>,
    plan: &str,
) -> Result<String> {
    let snapshots = scene::memberships(source, cut)?;
    let mut old = Table::with(&[("region", Kind::Channel), ("vertex", Kind::Vertex)]);
    let mut new = old.clone();
    for (name, &(a, b)) in &snapshots {
        if a == 0 {
            return Err("an empty old scope needs an explicit support".into());
        }
        insert(&mut old, name, a);
        insert(&mut new, name, b);
    }
    let (mut events, _) = Table::native(tree::validate(log, cut)?);
    let k = events.number("k")?;
    events.rows.retain(|r| r[k] == Cell::num(cut as i128));
    let n = events.rows.len();
    let mut reader = Reader {
        source,
        tables: BTreeMap::new(),
        facts: BTreeMap::new(),
        studied: BTreeSet::new(),
        evidence: format!("scope\tmotion\t{cut}\t{n}\n"),
        cells: 0,
    };
    reader.bind("events", events, "committed prefixes at the common cut")?;
    reader.bind("regions", old, "before")?;
    reader.bind("changed", new, "after")?;
    let mut rows = lines(plan);
    if rows.next().map(|(_, l)| l) != Some("scope motion") {
        return Err("expected motion scope".into());
    }
    let mut closed = false;
    for (line, s) in rows {
        if closed {
            return Err("material after scope".into());
        }
        let words = s.split_whitespace().collect::<Vec<_>>();
        match words.as_slice() {
            ["relation", "incidences", "=", "events", "orient", "regions"] => {
                incidence::bind(&mut reader)?;
                incidence::verify(&reader)?;
            }
            ["end"] => closed = true,
            ["relation" | "observe" | "check", ..] => reader
                .read(&words)
                .map_err(|e| format!("motion line {line}: {e}"))?,
            _ => return Err("unknown transport operation".into()),
        }
    }
    if !closed {
        return Err("expected end of transport".into());
    }
    // Compare with the separately emitted occupancy histogram consumed by
    // Main. In particular no emission inferred here can enter that histogram.
    let balance = lookup(&reader.tables, "balance")?;
    let fields = balance.indices(&[
        "count",
        "crossing",
        "sweep",
        "outward",
        "divergence",
        "boundary",
        "cancelled",
    ])?;
    let mut seen = BTreeSet::new();
    let mut seen_keys = BTreeSet::new();
    let paths = lookup(&reader.tables, "passage")?;
    let keys = paths.indices(&["region", "id"])?;
    for row in &paths.rows {
        if !seen_keys.insert(super::key(row, &keys)) {
            return Err("duplicate passage".into());
        }
    }
    if n == 0 || seen_keys.len() != n * snapshots.len() {
        return Err("incomplete passage coverage".into());
    }
    for row in &balance.rows {
        let region = row[balance.index("region")?].to_string();
        let numbers = fields
            .iter()
            .map(|&i| row[i].value()?.as_int())
            .collect::<Result<Vec<_>>>()?;
        let [count, cross, sweep, out, div, boundary, paired] = numbers[..] else {
            return Err("bad balance".into());
        };
        if !seen.insert(region.clone())
            || count != n as i128
            || paired != 0
            || div != boundary
            || boundary != cross
        {
            return Err("invalid cut balance".into());
        }
        let agree = |name: &str, value: i128| {
            if facts.get(name) == Some(&value) {
                Ok(())
            } else {
                Err(format!("occupancy and incidence disagree at @{name}"))
            }
        };
        if region == "moving" {
            agree("movingCount", count)?;
            agree("movingCross", cross)?;
            agree("movingSweep", sweep)?;
            agree("movingOutward", out)?;
        } else if region == "exterior" {
            agree("movingExterior", out)?;
        }
    }
    if seen != snapshots.into_keys().collect()
        || !seen.contains("moving")
        || !seen.contains("exterior")
    {
        return Err("incomplete named scopes".into());
    }
    Ok(reader.evidence)
}
