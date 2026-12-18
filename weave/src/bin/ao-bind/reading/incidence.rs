//! Passive, directed incidences for the regions declared in the view.
//! The two sides belong to one occurrence, even for a stationary event.
//! Traversal direction comes from before/after, never from fibre polarity.
use super::{lookup, Cell, Kind, Reader, Result, Table};
use std::collections::{BTreeMap, BTreeSet};

const FIELDS: [(&str, Kind); 7] = [
    ("k", Kind::Number),
    ("region", Kind::Vertex),
    ("id", Kind::Id),
    ("vertex", Kind::Vertex),
    ("side", Kind::Number),
    ("inside", Kind::Number),
    ("across", Kind::Number),
];

fn label(cell: &Cell) -> Result<&str> {
    match cell {
        Cell::Label(s) => Ok(s),
        _ => Err("expected an incidence label".into()),
    }
}

fn vertex(cell: &Cell) -> Result<&str> {
    let s = label(cell)?;
    if s.len() != 4 || !s.bytes().all(|c| matches!(c, b'0' | b'1')) {
        return Err("invalid incidence vertex".into());
    }
    Ok(s)
}

fn memberships(t: &Table) -> Result<BTreeMap<&str, BTreeSet<&str>>> {
    let (r, v) = (t.index("region")?, t.index("vertex")?);
    if !matches!(t.columns[r].1, Kind::Vertex | Kind::Channel)
        || t.columns[v].1 != Kind::Vertex
        || t.rows.is_empty()
    {
        return Err("expected nonempty region memberships on Q4".into());
    }
    let mut groups = BTreeMap::new();
    for row in &t.rows {
        let key = match t.columns[r].1 {
            Kind::Channel => {
                let name = label(&row[r])?;
                super::ident(name)?;
                name
            }
            _ => vertex(&row[r])?,
        };
        let members = groups.entry(key).or_insert_with(BTreeSet::new);
        if !members.insert(vertex(&row[v])?) {
            return Err("duplicate region membership".into());
        }
    }
    Ok(groups)
}

pub(super) fn bind(reader: &mut Reader<'_>) -> Result<()> {
    let groups = memberships(lookup(&reader.tables, "regions")?)?;
    let events = lookup(&reader.tables, "events")?;
    let k = events.number("k")?;
    let id = events.index("id")?;
    let a = events.index("before")?;
    let b = events.index("after")?;
    let size = events
        .rows
        .len()
        .checked_mul(2 * groups.len())
        .ok_or("incidence count")?;
    if size > 4_000_000usize.saturating_sub(reader.cells) / FIELDS.len() {
        return Err("incidence observation budget exceeded".into());
    }
    let mut fields = FIELDS;
    let regions = lookup(&reader.tables, "regions")?;
    fields[1].1 = regions.columns[regions.index("region")?].1;
    let mut t = Table::with(&fields);
    t.rows.reserve(size);
    for e in &events.rows {
        let from = vertex(&e[a])?;
        let to = vertex(&e[b])?;
        for (&region, members) in &groups {
            let x = members.contains(from);
            let y = members.contains(to);
            for (end, side, inside, across) in [(a, 1, x, !y), (b, -1, y, !x)] {
                t.rows.push(vec![
                    e[k].clone(),
                    Cell::Label(region.into()),
                    e[id].clone(),
                    e[end].clone(),
                    Cell::num(side),
                    Cell::num(inside.into()),
                    Cell::num(across.into()),
                ]);
            }
        }
    }
    reader.bind("incidences", t, "ordered event endpoints over regions")
}

// Verify the full set of occurrence/region/side keys before any projection.
// An omitted pair can leave a scalar check unchanged. Independently tally
// each directed boundary traversal once from the unsplit event relation.
pub(super) fn verify(reader: &Reader<'_>) -> Result<()> {
    let groups = memberships(lookup(&reader.tables, "regions")?)?;
    let events = lookup(&reader.tables, "events")?;
    let t = lookup(&reader.tables, "incidences")?;
    let k = events.number("k")?;
    let id = events.index("id")?;
    let a = events.index("before")?;
    let b = events.index("after")?;
    let mut endpoints = BTreeMap::new();
    let mut residual = BTreeMap::new();
    for e in &events.rows {
        let cut = e[k].value()?.as_int()?;
        let from = vertex(&e[a])?;
        let to = vertex(&e[b])?;
        if endpoints.insert(label(&e[id])?, (cut, from, to)).is_some() {
            return Err("repeated incidence source".into());
        }
        for (&region, members) in &groups {
            let expected = match (members.contains(from), members.contains(to)) {
                (true, false) => 1i128,
                (false, true) => -1,
                _ => 0,
            };
            *residual.entry((cut, region)).or_insert(0) += expected;
        }
    }
    let mut seen = BTreeSet::new();
    for row in &t.rows {
        let [k, region, id, v, side, inside, across] = row.as_slice() else {
            return Err("malformed incidence".into());
        };
        let (id, region) = (label(id)?, label(region)?);
        let &(cut, from, to) = endpoints.get(id).ok_or("unknown incidence source")?;
        let members = groups.get(region).ok_or("unknown region")?;
        let side = side.value()?.as_int()?;
        let (here, there) = match side {
            1 => (from, to),
            -1 => (to, from),
            _ => return Err("invalid incidence orientation".into()),
        };
        let inside = inside.value()?.as_int()?;
        if k.value()?.as_int()? != cut
            || vertex(v)? != here
            || inside != i128::from(members.contains(here))
            || across.value()?.as_int()? != i128::from(!members.contains(there))
            || !seen.insert((id, region, side))
        {
            return Err("incorrect or repeated incidence".into());
        }
        *residual.get_mut(&(cut, region)).ok_or("unknown cut")? -= side * inside;
    }
    if seen.len() != 2 * groups.len() * endpoints.len() {
        return Err("missing incidence channel".into());
    }
    if residual.values().any(|&n| n != 0) {
        return Err("endpoint and crossing totals disagree".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Reader<'static> {
        let mut r = Reader {
            source: "",
            tables: BTreeMap::new(),
            facts: BTreeMap::new(),
            studied: BTreeSet::new(),
            evidence: String::new(),
            cells: 0,
        };
        let data = "k\tid\tparent\ttoken\tbefore\tafter\ttip\tbip\tflip\n\
            1\t1\t0\t+1\t0000\t0001\t0\t0\t0\n\
            2\t2\t1\t+2\t0001\t0011\t0\t0\t0\n\
            2\t3\t1\t-2\t0001\t0011\t1\t0\t0\n\
            2\t4\t1\t0_H\t0001\t0001\t0\t0\t0\n\
            2\t5\t1\t0_D\t0001\t0001\t0\t0\t0\n";
        let (events, _) = Table::native(super::super::tree::validate(data, 2).unwrap());
        let mut regions = Table::with(&[("region", Kind::Vertex), ("vertex", Kind::Vertex)]);
        for v in ["0000", "0001"] {
            regions
                .rows
                .push(vec![Cell::Label("0000".into()), Cell::Label(v.into())]);
        }
        r.bind("events", events, "sample").unwrap();
        r.bind("regions", regions, "sample").unwrap();
        bind(&mut r).unwrap();
        r
    }

    #[test]
    fn orientation_follows_endpoints_and_preserves_stationary_occurrences() {
        let mut r = sample();
        verify(&r).unwrap();
        assert_eq!(r.tables["incidences"].rows.len(), 10);
        r.read(&[
            "relation",
            "out",
            "=",
            "incidences",
            "where",
            "inside",
            "==",
            "1",
            "and",
            "across",
            "==",
            "1",
        ])
        .unwrap();
        let out = &r.tables["out"].rows;
        assert_eq!(out.len(), 2);
        for (row, id) in out.iter().zip(["2", "3"]) {
            assert_eq!(label(&row[2]).unwrap(), id);
            assert_eq!(row[4], Cell::num(1));
        }
    }

    #[test]
    fn cancelling_deletions_and_other_damaged_pairs_fail_before_folding() {
        let mut r = sample();
        r.tables.get_mut("incidences").unwrap().rows.drain(..2);
        assert!(verify(&r).unwrap_err().contains("missing"));
        for (i, replacement) in [(4, Cell::num(-1)), (5, Cell::num(0)), (6, Cell::num(1))] {
            let mut r = sample();
            r.tables.get_mut("incidences").unwrap().rows[0][i] = replacement;
            assert!(verify(&r).is_err());
        }
    }
}
