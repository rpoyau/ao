//! Import the four native scene formats as passive, typed observations.
//! All selection, grouping and public bindings live in measures.ao.
use super::{
    lines, Cell,
    Cell::Label,
    Kind::{Channel, Id, Number, Path as Word},
    Reader, Result, Table,
};
use afc_core::{CarrierAtom, CommitKind, CommitTrace, IncomingEdge, Q4Axis};
use aod_observe::tracker::Tracker;
use std::{collections::BTreeMap, fs, path::Path};

const PLAN: &str = include_str!("../../../../main/book/r05/measures.ao");
const EVENTS: &str = "id,map,k,kind,left_id,right_id,left_word,right_word,axis_a,axis_b,count_a,count_b,pressure,lag,attention,emit_a,emit_b,receive_a,receive_b,hinge,end,vertex,outer_return";
const LIVE: &str = "map,k,left,right,ltips,rtips,hits,repeated,qualified,zero,applied,closed,open,qualified_closed";
const WITNESSES: &str = "k,left_word,right_word,hits,counts,pressure,lag,attention,applied,current_before,current_after";

fn number(s: &str) -> Result<i64> {
    s.parse::<i64>().map_err(|_| format!("bad integer {s:?}"))
}
fn n(s: &str) -> Result<Cell> {
    Ok(Cell::num(number(s)?.into()))
}
fn label(s: &str) -> Cell {
    Label(s.into())
}
fn field<'a>(line: &'a str, key: &str) -> Result<&'a str> {
    let mut values = line
        .split_ascii_whitespace()
        .filter_map(|s| s.split_once('='))
        .filter_map(|(name, v)| (name == key && !v.is_empty()).then_some(v));
    match (values.next(), values.next()) {
        (Some(v), None) => Ok(v),
        _ => Err(format!("expected unique {key} in native observation")),
    }
}
fn records<'a>(s: &'a str, head: &str) -> Result<std::str::Lines<'a>> {
    let mut rows = s.lines();
    if rows.next() != Some(head) || rows.clone().next().is_none() {
        return Err("empty or incompatible native table".into());
    }
    Ok(rows)
}

// Re-expand the signed local word for the existing passive tracker. The
// native printer expands optional dwell, so reattach it to the closing edge.
// Each call is a fresh, isolated lineage. No observation can enter the owner.
fn tips(word: &str, k: i64) -> Result<BTreeMap<i64, usize>> {
    let mut tracker = Tracker::default();
    let mut e = CommitTrace::EMPTY_EVENT;
    let mut found = BTreeMap::new();
    for token in word.split('/') {
        e.cut += 1;
        e.prev_vertex = e.vertex;
        match token.as_bytes() {
            b"D" => {
                e.dwell_burst_len += 1;
                continue;
            }
            b"H" if e.dwell_burst_len == 0 => {
                e.kind = CommitKind::HingeEntry;
                e.atom = CarrierAtom::HINGE;
            }
            [sign @ (b'+' | b'-'), axis @ b'1'..=b'4'] => {
                let a = Q4Axis::ALL[usize::from(axis - b'1')];
                e.kind = CommitKind::EdgeStep;
                e.vertex = e.vertex.step(a);
                e.incoming = IncomingEdge::Axis(a);
                e.atom = if *sign == b'+' {
                    CarrierAtom::POS
                } else {
                    CarrierAtom::NEG
                };
            }
            _ => return Err("invalid local token in committed word".into()),
        }
        if let Some(tip) = tracker
            .observe(&e, 0)
            .map_err(|e| format!("local observation {e:?}"))?
        {
            found.insert(tip.cut, tip.rd);
        }
        e.dwell_burst_len = 0;
    }
    if e.cut != k {
        return Err("word length disagrees with declared cut".into());
    }
    Ok(found)
}

fn folds(r: &mut Reader<'_>, text: &str) -> Result<()> {
    let mut table = Table::with(&[
        ("map", Id),
        ("id", Id),
        ("k", Number),
        ("leftId", Id),
        ("rightId", Id),
        ("endCut", Number),
        ("vertex", Number),
        ("returned", Number),
        ("certificate", Number),
    ]);
    for (i, line) in records(text, EVENTS)?.enumerate() {
        let cells: [&str; 23] = line
            .split(',')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "bad fold row")?;
        let k = number(cells[2])?;
        if cells[3] != "local" || number(cells[0])? != i as i64 {
            return Err("expected ordered local fold evidence".into());
        }
        for side in [6, 7] {
            let word = cells[side];
            let [b'E', axis @ b'1'..=b'4'] = cells[side + 2].as_bytes() else {
                return Err("invalid fold axis".into());
            };
            if !tips(word, k)?.contains_key(&k) || word.as_bytes().last() != Some(axis) {
                return Err("fold operand lacks fresh matching return".into());
            }
        }
        let returned = !cells[22].is_empty();
        if returned != (cells[8] == cells[9]) {
            return Err("axis disagreement with outer certificate".into());
        }
        table.rows.push(vec![
            label(cells[1]),
            label(cells[0]),
            n(cells[2])?,
            label(cells[4]),
            label(cells[5]),
            n(cells[20])?,
            n(cells[21])?,
            Cell::num(returned.into()),
            if returned {
                n(cells[22])?
            } else {
                Cell::num(0)
            },
        ]);
    }
    r.bind("proposals", table, "folds events")
}

fn tower(r: &mut Reader<'_>, text: &str) -> Result<()> {
    let (preamble, data) = text.split_at(text.find(LIVE).ok_or("missing live rows")?);
    let mut maps = Table::with(&[("map", Id), ("ownerA", Id), ("ownerB", Id), ("outer", Id)]);
    for line in preamble.lines().filter(|s| s.starts_with("map=")) {
        maps.rows.push(
            ["map", "from", "to", "outer"]
                .iter()
                .map(|key| field(line, key).map(label))
                .collect::<Result<_>>()?,
        );
    }
    let mut rows = Table::with(&[
        ("map", Id),
        ("k", Number),
        ("attempts", Number),
        ("closed", Number),
        ("open", Number),
    ]);
    for line in records(data, LIVE)? {
        let f: [&str; 14] = line
            .split(',')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "bad live row")?;
        rows.rows
            .push(vec![label(f[0]), n(f[1])?, n(f[6])?, n(f[11])?, n(f[12])?]);
    }
    r.bind("lifts", maps, "tower interfaces")?;
    r.bind("tower", rows, "tower live")
}

fn motion(r: &mut Reader<'_>, text: &str) -> Result<()> {
    let mut occupancy = Table::with(&[
        ("region", Channel),
        ("cross", Number),
        ("sweep", Number),
        ("outward", Number),
        ("weight", Number),
    ]);
    let mut domains = Table::with(&[
        ("region", Channel),
        ("start", Number),
        ("endCut", Number),
        ("endpoints", Number),
    ]);
    for line in text.lines() {
        let value = |key| n(field(line, key)?);
        if line.starts_with("window ") {
            domains.rows.push(vec![
                label(field(line, "name")?),
                value("start")?,
                value("end")?,
                value("endpoints")?,
            ]);
        } else if line.starts_with("occupancy ") {
            occupancy.rows.push(vec![
                label(field(line, "name")?),
                value("cross")?,
                value("sweep")?,
                value("outward")?,
                value("count")?,
            ]);
        }
    }
    let mut regions = Table::with(&[("moving", Channel), ("exterior", Channel)]);
    regions.rows.push(vec![label("moving"), label("exterior")]);
    r.bind("regions", regions, "motion named scopes")?;
    r.bind("domains", domains, "motion windows")?;
    r.bind("occupancy", occupancy, "motion occupancy")
}

fn contact(r: &mut Reader<'_>, source: &str, text: &str) -> Result<()> {
    let program = crate::live::Program::compile(source)?;
    let [pair] = program.plan.relations.as_slice() else {
        return Err("expected a single directed comparison".into());
    };
    let mut exposure = Table::with(&[("lo", Number), ("hi", Number)]);
    exposure
        .rows
        .push(vec![Cell::num(pair.u.into()), Cell::num(pair.v.into())]);
    let mut left = Table::with(&[("row", Number), ("tip", Number), ("span", Number)]);
    let mut right = left.clone();
    let mut table = Table::with(&[
        ("row", Number),
        ("k", Number),
        ("left", Word),
        ("right", Word),
        ("parentA", Word),
        ("parentB", Word),
        ("beatsA", Number),
        ("beatsB", Number),
        ("pressure", Number),
        ("lag", Number),
        ("attention", Number),
        ("applied", Number),
        ("before", Number),
        ("after", Number),
    ]);
    for (i, line) in records(text, WITNESSES)?.enumerate() {
        let [k, a, b, hits, counts, pressure, lag, attention, applied, before, after]: [&str; 11] =
            line.split(',')
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| "bad witness row")?;
        let k = number(k)?;
        if !(pair.u < k && k <= pair.v) {
            return Err("comparison outside declared window".into());
        }
        let (a_count, b_count) = counts.split_once('/').ok_or("missing recurrence counts")?;
        let (x, y) = (tips(a, k)?, tips(b, k)?);
        let common = x
            .keys()
            .filter(|t| y.contains_key(t))
            .map(i64::to_string)
            .collect::<Vec<_>>();
        if common.join("/") != hits {
            return Err("joint cuts disagree with reported contacts".into());
        }
        let row = Cell::num(i as i128 + 1);
        for (dest, observed) in [(&mut left, x), (&mut right, y)] {
            for (tip, span) in observed {
                dest.rows.push(vec![
                    row.clone(),
                    Cell::num(tip.into()),
                    Cell::num(span as i128),
                ]);
            }
        }
        let applied = applied
            .parse::<bool>()
            .map_err(|_| "invalid response flag")?;
        table.rows.push(vec![
            row,
            Cell::num(k.into()),
            label(a),
            label(b),
            label(a.rsplit_once('/').ok_or("missing prior left word")?.0),
            label(b.rsplit_once('/').ok_or("missing prior right word")?.0),
            n(a_count)?,
            n(b_count)?,
            n(pressure)?,
            n(lag)?,
            n(attention)?,
            Cell::num(applied.into()),
            n(before)?,
            n(after)?,
        ]);
    }
    r.bind("exposure", exposure, "contact directed window")?;
    r.bind("witnesses", table, "contact witness")?;
    r.bind("leftTips", left, "contact left word tracker")?;
    r.bind("rightTips", right, "contact right word tracker")
}

fn reader() -> Reader<'static> {
    Reader {
        source: "",
        tables: Default::default(),
        facts: Default::default(),
        studied: Default::default(),
        evidence: "scope\tmeasures\n".into(),
        cells: 0,
    }
}

pub(crate) fn facts(dir: &Path) -> Result<BTreeMap<String, i128>> {
    let read = |file: &str| fs::read_to_string(dir.join(file)).map_err(|e| format!("{file}: {e}"));
    let mut r = reader();
    folds(&mut r, &read("folds.tsv")?)?;
    tower(&mut r, &read("tower.tsv")?)?;
    motion(&mut r, &read("motion.tsv")?)?;
    contact(&mut r, &read("contact.ao")?, &read("contact.tsv")?)?;
    // Publish the same per-lineage tip rows for the equation observer.
    // This leaves the R05 evidence stream and its scoped plan unchanged.
    let prior = std::mem::take(&mut r.evidence);
    for which in ["leftTips", "rightTips"] {
        r.read(&["observe", which, "row", "tip", "span"])?;
    }
    fs::write(dir.join("contact.tips.tsv"), &r.evidence).map_err(|e| e.to_string())?;
    r.evidence.clear();
    r.read(&["observe", "lifts", "map", "ownerA", "ownerB", "outer"])?;
    fs::write(dir.join("tower.maps.tsv"), &r.evidence).map_err(|e| e.to_string())?;
    r.evidence = prior;
    let mut program = lines(PLAN);
    if program.next().map(|s| s.1) != Some("scope measures") {
        return Err("unbound measures scope".into());
    }
    let mut closed = false;
    for (i, line) in program {
        if closed {
            return Err("trailing material in measures.ao".into());
        }
        if line == "end" {
            closed = true;
            continue;
        }
        r.read(&line.split_ascii_whitespace().collect::<Vec<_>>())
            .map_err(|e| format!("measures.ao:{i}: {e}"))?;
    }
    if !closed {
        return Err("unclosed measures scope".into());
    }
    fs::write(dir.join("measures.read.tsv"), r.evidence).map_err(|e| e.to_string())?;
    r.facts
        .into_iter()
        .map(|(k, v)| Ok((k, v.as_int()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_words_preserve_hinge_dwell_and_consumed_legs() {
        let observed = tips("+1/H/D/-1/H/+1", 6).unwrap();
        assert_eq!(observed.into_iter().collect::<Vec<_>>(), vec![(4, 4)]);
        assert!(tips("+1/H/-1", 4).is_err());
        assert!(tips("+1/D/-1", 3).unwrap().is_empty());
        assert!(tips("+1/H/-5", 3).is_err());
    }

    #[test]
    fn comparison_needs_matching_contacts_before_response() {
        let src = "realize shell E1 E2 E3 E4\n0|- a = 1:2:6\n0|- b = 1:2:6\n1|- pair = a ++ b\n0|- initial a +1\n0|- initial b -1\n0 ⊢ (B, ∂_T B, (0,7])\na ⋈_B b\na --(RCD)--> b\n";
        let log =
            format!("{WITNESSES}\n6,+1/H/-1/-1/H/+1,-1/H/+1/+1/H/-1,3/6,1/1,9,0,0,false,0,0\n");
        contact(&mut reader(), src, &log).unwrap();
        assert!(contact(&mut reader(), src, &log.replace("3/6", "3/5")).is_err());
    }
}
