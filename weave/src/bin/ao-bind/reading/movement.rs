//! Read-only moving observations. Inputs are the original typed event and
//! membership relations. The separate weighted control receives only its own
//! seven input entries and the old/new sets, never the reference answer.
use super::{lookup, Cell, Kind, Reader, Result, Table};
use std::collections::{BTreeMap, BTreeSet};

fn site(value: &str) -> Result<usize> {
    if value.len() != 4 || !value.bytes().all(|c| matches!(c, b'0' | b'1')) {
        return Err("a move needs Q4 centres".into());
    }
    usize::from_str_radix(value, 2).map_err(|_| "bad centre".into())
}
fn vertex(cell: &Cell) -> Result<usize> {
    match cell {
        Cell::Label(value) => site(value),
        _ => Err("not a vertex".into()),
    }
}
fn integer(cell: &Cell) -> Result<i128> {
    cell.value()?.as_int()
}
fn cuts(reader: &Reader<'_>) -> Result<usize> {
    let n = integer(&lookup(&reader.tables, "window")?.one("end")?.1)?;
    if !(1..=8).contains(&n) {
        return Err("bad observation horizon".into());
    }
    Ok(n as usize)
}
pub(super) fn bind(r: &mut Reader<'_>, centres: &[&str]) -> Result<()> {
    use Kind::{Channel, Number, Vertex};
    let end = cuts(r)?;
    if !(end + 1..=9).contains(&centres.len()) {
        return Err("bind the centre at cut zero and every observed cut".into());
    }
    for c in centres {
        site(c)?;
    }
    let mut route = Table::with(&[("k", Number), ("prior", Vertex), ("next", Vertex)]);
    for (k, pair) in centres.windows(2).take(end).enumerate() {
        route.rows.push(vec![
            Cell::num(k as i128 + 1),
            Cell::Label(pair[0].into()),
            Cell::Label(pair[1].into()),
        ]);
    }
    r.bind("route", route, "move route through consecutive centres")?;

    // These are compile-time source fixtures. Only the three integer lists
    // in the compact, pinned RC-032 input object enter this projection. No
    // general JSON parser or file access from an authored view is involved.
    let current = include_str!("../../../../manual1/fields/current.ao");
    let sets = current
        .lines()
        .find_map(|s| s.strip_prefix("move moving "))
        .and_then(|s| s.split_once(" -> "))
        .ok_or("missing Manual I movement")?;
    let old = super::super::scene::vertices(sets.0)?;
    let new = super::super::scene::vertices(sets.1)?;
    let mut region = Table::with(&[("vertex", Vertex), ("was", Number), ("now", Number)]);
    for v in 0..16 {
        region.rows.push(vec![
            Cell::Label(format!("{v:04b}")),
            Cell::num(((old >> v) & 1).into()),
            Cell::num(((new >> v) & 1).into()),
        ]);
    }
    r.bind("controlRegion", region, "Manual I current.ao moving")?;
    let inputs = include_str!("../../../../lang/evidence/native.json")
        .split_once("\"RC-032\":{")
        .and_then(|(_, s)| s.split_once("\"inputs\":{"))
        .and_then(|(_, s)| s.split_once(",\"wire_cuts\":"))
        .map(|(s, _)| s)
        .ok_or("missing RC-032 inputs")?;
    let mut supply = Table::with(&[
        ("sample", Number),
        ("channel", Channel),
        ("ordinal", Number),
        ("amount", Number),
        ("transverse", Number),
        ("signed", Number),
        ("emitted", Number),
    ]);
    for (index, (name, channel)) in [
        ("crossing_edge_fluxes", "cross"),
        ("swept_vertex_fluxes", "sweep"),
        ("shedding_edge_fluxes", "shed"),
    ]
    .into_iter()
    .enumerate()
    {
        let values = inputs
            .split_once(&format!("\"{name}\":["))
            .and_then(|(_, s)| s.split_once(']'))
            .ok_or("missing RC-032 channel")?
            .0;
        for (i, item) in values.split(',').enumerate() {
            let value = item.parse::<i64>().map_err(|_| "bad RC-032 amount")? as i128;
            let mut row = vec![
                Cell::num(1),
                Cell::Label(channel.into()),
                Cell::num(i as i128 + 1),
                Cell::num(value),
            ];
            row.extend((0..3).map(|j| Cell::num(if j == index { value } else { 0 })));
            supply.rows.push(row);
        }
    }
    r.bind("supply", supply, "Manual I RC-032 weighted components")
}

// Independently replay every exposure from raw occurrence IDs. A correct
// scalar sum alone cannot certify a census, even at a stationary cut.
pub(super) fn verify(r: &Reader<'_>) -> Result<()> {
    let table = |name| lookup(&r.tables, name);
    let end = cuts(r)?;
    let mut cells = [0u16; 16];
    let regions = table("regions")?;
    let (i, j) = (regions.index("region")?, regions.index("vertex")?);
    for row in &regions.rows {
        cells[vertex(&row[i])?] |= 1 << vertex(&row[j])?;
    }
    let inside = |a: usize, v: usize| i128::from((cells[a] >> v) & 1);
    let mut counts = BTreeMap::new();
    let events = table("events")?;
    let (k, u, v) = (
        events.index("k")?,
        events.index("before")?,
        events.index("after")?,
    );
    for row in &events.rows {
        let edge = (
            integer(&row[k])? as usize,
            vertex(&row[u])?,
            vertex(&row[v])?,
        );
        *counts.entry(edge).or_insert(0i128) += 1;
    }
    let mut seen = BTreeSet::new();
    let mut totals = BTreeMap::new();
    let channels = table("transport")?;
    let keys = channels.indices(&["k", "prior", "next", "before", "after"])?;
    let fields = channels.indices(&[
        "multiplicity",
        "departure",
        "arrival",
        "admitted",
        "crossing",
        "sweep",
        "relative",
    ])?;
    for row in &channels.rows {
        let cut = integer(&row[keys[0]])? as usize;
        let (a, b, u, v) = (
            vertex(&row[keys[1]])?,
            vertex(&row[keys[2]])?,
            vertex(&row[keys[3]])?,
            vertex(&row[keys[4]])?,
        );
        let &n = counts.get(&(cut, u, v)).ok_or("unobserved moving edge")?;
        let (x, y, z) = (inside(a, u), inside(a, v), inside(b, v));
        if !seen.insert((cut, a, b, u, v)) {
            return Err("repeated transport channel".into());
        }
        for (&col, want) in fields.iter().zip([n, x, y, z, x - y, z - y, x - z]) {
            if integer(&row[col])? != want {
                return Err("changed moving endpoint or channel".into());
            }
        }
        let sums = totals.entry((cut, a, b)).or_insert([0i128; 5]);
        let outside = (1 - x) - (1 - z);
        for (s, t) in sums.iter_mut().zip([1, x - y, z - y, x - z, outside]) {
            *s += t * n;
        }
    }
    if seen.len() != counts.len() * 256 || totals.len() != end * 256 {
        return Err("incomplete moving support".into());
    }
    let motion = table("motion")?;
    let keys = motion.indices(&["k", "prior", "next"])?;
    let values = motion.indices(&["population", "crossing", "sweep", "relative", "exterior"])?;
    for row in &motion.rows {
        let pair = (
            integer(&row[keys[0]])? as usize,
            vertex(&row[keys[1]])?,
            vertex(&row[keys[2]])?,
        );
        let expected = totals.remove(&pair).ok_or("unknown or repeated motion")?;
        for (&col, want) in values.iter().zip(expected) {
            if integer(&row[col])? != want {
                return Err("motion disagrees with occurrences".into());
            }
        }
    }
    if !totals.is_empty() {
        return Err("missing motion".into());
    }
    // Check each complete prefix against both ends. Order by local cut,
    // never by the numeric spelling of its opaque event ID.
    let route = table("route")?;
    let mut centres = vec![vertex(&route.rows[0][1])?];
    for row in &route.rows {
        centres.push(vertex(&row[2])?);
    }
    let mut traces = BTreeMap::new();
    let (id, parent) = (events.index("id")?, events.index("parent")?);
    for row in &events.rows {
        let cut = integer(&row[k])? as usize;
        let x = inside(centres[cut - 1], vertex(&row[u])?);
        let y = inside(centres[cut - 1], vertex(&row[v])?);
        let z = inside(centres[cut], vertex(&row[v])?);
        let [start, last, cross, sweep, _] = if cut == 1 {
            [x, x, 0, 0, 0]
        } else {
            *traces
                .get(&row[parent].to_string())
                .ok_or("missing parent trail")?
        };
        if last != x {
            return Err("inconsistent intermediate membership".into());
        }
        traces.insert(
            row[id].to_string(),
            [start, z, cross + x - y, sweep + z - y, start - z],
        );
    }
    let trail = table("trail")?;
    let key = trail.index("id")?;
    let columns = trail.indices(&["initial", "final", "crossing", "sweep", "relative"])?;
    for row in &trail.rows {
        let sums = traces
            .remove(&row[key].to_string())
            .ok_or("unknown or duplicated trail")?;
        for (&i, want) in columns.iter().zip(sums) {
            if integer(&row[i])? != want {
                return Err("moving lineage mismatch".into());
            }
        }
    }
    if !traces.is_empty() {
        return Err("incomplete moving histories".into());
    }
    let mut expected = [0i128; 4];
    for row in &table("supply")?.rows {
        for i in 0..3 {
            expected[i] += integer(&row[i + 4])?;
        }
    }
    expected[3] = expected[0] - expected[1] + expected[2];
    for (name, want) in ["crossing", "sweep", "shed", "outward"]
        .iter()
        .zip(expected)
    {
        if integer(&table("control")?.one(name)?.1)? != want {
            return Err("weighted control disagrees with its supplied terms".into());
        }
    }
    Ok(())
}
