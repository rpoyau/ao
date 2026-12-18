//! The §4 sensor boundary. Transfer the plan, selected studies, occurrence
//! relation and an independent expression projection. A resumed reader
//! has no scene, calls no carrier and derives its own results before
//! comparing the independently recovered expressions.
use super::{
    lines, paper, project_events,
    relation::ident,
    tree::{self, Event},
    Result,
};
use std::{collections::BTreeMap, fmt::Write};

pub(crate) fn scope(plan: &str) -> Result<&str> {
    let mut words = lines(plan)
        .next()
        .ok_or("missing scope")?
        .1
        .split_whitespace();
    let (Some("scope"), Some(name), None) = (words.next(), words.next(), words.next()) else {
        return Err("expected scope NAME".into());
    };
    ident(name)?;
    Ok(name)
}

// Source positions are part of the study receipt. Skip the unrelated
// manuscript spans and restore their positions with empty lines.
const MAX_LINE: usize = 1 << 20;
fn studies(book: &str, plan: &str) -> Result<Vec<u8>> {
    let mut spans = BTreeMap::new();
    for (_, line) in lines(plan) {
        let mut words = line.split_ascii_whitespace();
        if words.next() != Some("study") {
            continue;
        }
        let (at, body) = paper::study_source(book, words.next().ok_or("missing study name")?)?;
        if at > MAX_LINE || spans.insert(at, body).is_some() {
            return Err("invalid study location".into());
        }
    }
    let mut out = String::new();
    for (start, body) in spans {
        writeln!(out, "{start}").unwrap();
        out.push_str(&body)
    }
    Ok(out.into_bytes())
}

fn utf8(data: &[u8]) -> Result<&str> {
    std::str::from_utf8(data).map_err(|_| "invalid retained UTF-8".into())
}

fn recover_studies(data: &[u8], plan: &str) -> Result<String> {
    let mut rest = utf8(data)?;
    let mut book = String::new();
    let mut next = 1;
    while !rest.is_empty() {
        let (line, body) = rest.split_once('\n').ok_or("truncated study header")?;
        let start = line
            .parse::<usize>()
            .map_err(|_| "invalid source position")?;
        if !(next..=MAX_LINE).contains(&start) || !body.starts_with("study ") {
            return Err("invalid study span".into());
        }
        let n = body.find("\nend\n").ok_or("truncated study")? + 5;
        book.push_str(&"\n".repeat(start - next));
        book.push_str(&body[..n]);
        next = start + body[..n].lines().count();
        rest = &body[n..];
    }
    if studies(&book, plan)? != data {
        return Err("noncanonical or unused study".into());
    }
    Ok(book)
}

// Sensor spelling only. IDs are arbitrary nonzero u64 values and parent
// links are carried independently. Never infer a token from an address.
const TOKENS: [&str; 10] = ["0_H", "0_D", "+1", "-1", "+2", "-2", "+3", "-3", "+4", "-4"];

fn put(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push((n as u8) | 128);
        n >>= 7
    }
    out.push(n as u8);
}

fn take(input: &mut &[u8]) -> Result<u8> {
    let (x, rest) = input.split_first().ok_or("truncated occurrence")?;
    *input = rest;
    Ok(*x)
}
fn get(input: &mut &[u8]) -> Result<u64> {
    let mut n = 0;
    for shift in (0..64).step_by(7) {
        let b = take(input)?;
        if (shift == 63 && b > 1) || (shift > 0 && b == 0) {
            return Err("invalid occurrence integer".into());
        }
        n |= ((b & 127) as u64) << shift;
        if b < 128 {
            return Ok(n);
        }
    }
    Err("oversized occurrence integer".into())
}

// Per cut, a count followed by (id, parent, endpoint pair, token and
// return flags). A cut bucket preserves the declared time and multiplicity.
fn pack(events: &[Event], horizon: usize) -> Result<Vec<u8>> {
    let mut out = vec![horizon as u8];
    let mut rest = events;
    for k in 1..=horizon {
        let size = rest.partition_point(|e| e.k == k);
        let (level, tail) = rest.split_at(size);
        put(&mut out, size as u64);
        for e in level {
            put(&mut out, e.id);
            put(&mut out, e.parent);
            let vertex = |s: &str| u8::from_str_radix(s, 2).map_err(|_| "invalid vertex");
            out.push(vertex(&e.before)? << 4 | vertex(&e.after)?);
            let role = TOKENS
                .iter()
                .position(|&s| s == e.token)
                .ok_or("unknown token")? as u8;
            out.push(role << 3 | e.tip << 2 | e.bip << 1 | e.flip);
        }
        rest = tail;
    }
    if !rest.is_empty() {
        return Err("unconsumed occurrences".into());
    }
    Ok(out)
}

fn unpack(mut data: &[u8]) -> Result<(Vec<Event>, usize)> {
    let horizon = take(&mut data)? as usize;
    if !(1..=8).contains(&horizon) {
        return Err("invalid retained horizon".into());
    }
    let mut rows = Vec::new();
    for k in 1..=horizon {
        let count = get(&mut data)?;
        if count == 0 || count > data.len() as u64 / 4 {
            return Err("invalid cut population".into());
        }
        for _ in 0..count {
            let id = get(&mut data)?;
            let parent = get(&mut data)?;
            let endpoints = take(&mut data)?;
            let role = take(&mut data)?;
            let token = TOKENS
                .get((role >> 3) as usize)
                .ok_or("invalid retained role")?;
            rows.push(Event {
                k,
                id,
                parent,
                token: token.to_string(),
                before: format!("{:04b}", endpoints >> 4),
                after: format!("{:04b}", endpoints & 15),
                tip: role >> 2 & 1,
                bip: role >> 1 & 1,
                flip: role & 1,
            });
        }
    }
    if !data.is_empty() {
        return Err("trailing occurrence data".into());
    }
    tree::validate_ordered(&rows, horizon)?;
    Ok((rows, horizon))
}

// One independently recoverable row per visible history. The cut is
// explicit, and each vertex occupies one hexadecimal digit, including
// leading zero. Values retain the exact canonical R01 symbolic spelling.
fn expressions(receipt: &str) -> Result<Vec<u8>> {
    let mut blocks = BTreeMap::new();
    let mut calcs = String::new();
    for record in receipt.lines() {
        let fields = record.split('\t').collect::<Vec<_>>();
        let (k, path, index, terms) = match fields.as_slice() {
            ["forms", k, path, all, direct, _, _] => (*k, *path, 0, format!("{all}\t{direct}")),
            ["orientedForms", k, path, net] => (*k, *path, 1, net.to_string()),
            ["equivalence", k, path, full, local] => (*k, *path, 2, format!("{full}\t{local}")),
            ["calc", study, name, value, _] => {
                writeln!(calcs, "{study}.{name}\t{value}").unwrap();
                continue;
            }
            _ => continue,
        };
        let mut vertices = String::new();
        for v in path.split(',') {
            let n = u8::from_str_radix(v, 2).map_err(|_| "invalid visible path")?;
            if v.len() != 4 {
                return Err("expected a Q4 path".into());
            }
            write!(vertices, "{n:x}").unwrap();
        }
        if vertices.len().to_string() != k {
            return Err("inconsistent cut and path".into());
        }
        let entry = blocks.entry((k, vertices)).or_insert([None, None, None]);
        if entry[index].replace(terms).is_some() {
            return Err("repeated symbolic projection".into());
        }
    }
    if blocks.is_empty() {
        return Err("missing symbolic projections".into());
    }
    let mut out = String::new();
    for ((k, path), [forms, net, conditionals]) in blocks {
        let forms = forms.ok_or("missing formal sum")?;
        let net = net.ok_or("missing signed projection")?;
        let conditional = conditionals.as_deref().unwrap_or("-\t-");
        writeln!(out, "{k}\t{path}\t{forms}\t{net}\t{conditional}").unwrap();
    }
    out.push_str(&calcs);
    Ok(out.into_bytes())
}

pub(crate) fn capture(book: &str, plan: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let program = paper::scene(book, scope(plan)?)?;
    let (log, horizon) = super::super::scene::committed(&program)?;
    let rows = tree::validate(&log, horizon)?;
    let events = pack(&rows, horizon)?;
    let receipt = project_events(book, plan, rows, horizon)?;
    Ok(vec![
        ("plan".into(), plan.as_bytes().to_vec()),
        ("studies".into(), studies(book, plan)?),
        ("events".into(), events),
        ("expressions".into(), expressions(&receipt)?),
    ])
}

pub(crate) fn recompute(parts: &[(String, Vec<u8>)]) -> Result<String> {
    Ok(restore(parts, None)?.0)
}
pub(crate) fn restore(parts: &[(String, Vec<u8>)], view: Option<&str>) -> Result<(String, String)> {
    if parts
        .iter()
        .map(|(k, _)| k.as_str())
        .ne(["plan", "studies", "events", "expressions"])
    {
        return Err("missing, reordered or repeated section part".into());
    }
    let plan = utf8(&parts[0].1)?;
    scope(plan)?;
    let book = recover_studies(&parts[1].1, plan)?;
    let (rows, horizon) = unpack(&parts[2].1)?;
    let reader = super::evaluate(&book, plan, rows, horizon)?;
    // This is the first access to the result values. They never enter
    // the arithmetic, selection, ancestry fold, or law comparison.
    if expressions(&reader.evidence)? != parts[3].1 {
        return Err("retained expressions disagree with recomposed histories".into());
    }
    match view {
        None => Ok((reader.evidence, String::new())),
        Some(layout) => {
            super::atlas::validate_plan(plan)?;
            super::atlas::render(reader, layout)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOOK: &str = include_str!("../../../../AOD.ao");
    const PLAN: &str = include_str!("../../../../main/book/r01/section4.ao");

    #[test]
    fn recovered_links_rebuild_every_reader_record() {
        let parts = capture(BOOK, PLAN).unwrap();
        assert_eq!(parts[0].1, PLAN.as_bytes());
        assert!(!utf8(&parts[1].1).unwrap().contains("native transition at"));
        let raw = utf8(&parts[3].1).unwrap();
        assert!(
            raw.contains("4\t0133\t56*x + 43*y\t2*x + y\t0\t56/99*x + 43/99*y\t2/3*x + 1/3*y\n")
        );
        assert!(raw.contains("4\t0113\t86*y\t2*y\t0\ty\ty\n"));
        let restored = recompute(&parts).unwrap();
        assert_eq!(restored, super::super::run(BOOK, PLAN).unwrap());
        eprintln!(
            "retained field sizes {:?}",
            parts.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>()
        );
    }

    #[test]
    fn support_and_values_are_independently_required() {
        let parts = capture(BOOK, PLAN).unwrap();
        for index in 0..parts.len() {
            let mut bad = parts.clone();
            bad.remove(index);
            assert!(recompute(&bad).is_err());
        }
        for index in [1, 2, 3] {
            let mut bad = parts.clone();
            bad[index].1.pop();
            assert!(recompute(&bad).is_err());
        }
        let mut wrong = parts.clone();
        wrong[3].1[0] ^= 1;
        assert!(recompute(&wrong).unwrap_err().contains("disagree"));
        let mut wrong = parts.clone();
        wrong[0].1 = PLAN.replace("0001=x", "0001=z").into_bytes();
        assert!(recompute(&wrong).unwrap_err().contains("disagree"));
        let (mut rows, h) = unpack(&parts[2].1).unwrap();
        rows.last_mut().unwrap().parent = u64::MAX;
        let mut wrong = parts;
        wrong[2].1 = pack(&rows, h).unwrap();
        assert!(recompute(&wrong).unwrap_err().contains("missing parent"));
    }

    #[test]
    fn links_are_opaque_even_at_extreme_ids() {
        let row = Event {
            k: 1,
            id: u64::MAX,
            parent: 0,
            token: "+1".into(),
            before: "0000".into(),
            after: "0001".into(),
            tip: 0,
            bip: 0,
            flip: 0,
        };
        let data = pack(std::slice::from_ref(&row), 1).unwrap();
        assert_eq!(unpack(&data).unwrap().0, vec![row]);
        for i in 0..data.len() {
            assert!(unpack(&data[..i]).is_err())
        }
        assert!(get(&mut &[128, 0][..]).is_err());
        assert!(get(&mut &[255; 10][..]).is_err());
    }
}
