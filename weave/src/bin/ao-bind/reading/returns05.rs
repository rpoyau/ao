//! Import passive native reads. Only the declarations in returns.ao
//! select histories and bind study facts. Never infer a tip from a walk.
use super::{
    lines, tree,
    Cell::{self, Label},
    Kind::*,
    Reader, Result, Table, Tables,
};
use crate::scene;
use ao_target_x86_64::{sha256_bytes, sha256_hex};
use ao_tiny::distinction::{compile, Kind::Bip, Selection, Setup, View};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const PLAN: &str = include_str!("../../../../main/book/r05/returns.ao");
const COMMON: &str = "anchor scope owner k id parent token before after start hinge tip bip flip";
const MONON: &str = " read.M";
const WAVE: &str = " C.id C.dwell C.traversals C.phase N R R.previous R.separation W.origin S L";
const CLIPS: &str = " C.id C.dwell C.traversals C.phase R R.previous R.separation W.origin S A B U";
type Row<'a> = Vec<&'a str>;
type Rows<'a> = BTreeMap<u64, Row<'a>>;

fn number(s: &str) -> Result<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|n| n.to_string() == s)
        .ok_or_else(|| format!("invalid native count {s}"))
}
fn n(i: u64) -> Cell {
    Cell::num(i.into())
}
fn flag(x: bool) -> Cell {
    n(u64::from(x))
}
fn label(x: &str) -> Cell {
    Label(x.to_owned())
}
fn vertex(s: &str) -> Result<u16> {
    if s.len() != 4 || !s.bytes().all(|c| matches!(c, b'0' | b'1')) {
        return Err("invalid prefix vertex".into());
    }
    u16::from_str_radix(s, 2).map_err(|_| "invalid prefix vertex".into())
}
fn digit(s: &str) -> Result<u8> {
    match s.as_bytes() {
        b"0_H" => Ok(9),
        b"0_D" => Ok(10),
        [sign @ (b'+' | b'-'), axis @ b'1'..=b'4'] => Ok(axis - b'0' + 4 * u8::from(*sign == b'-')),
        _ => Err("invalid prefix token".into()),
    }
}
fn read_table<'a>(text: &'a str, suffix: &str) -> Result<Rows<'a>> {
    let mut lines = text
        .strip_suffix('\n')
        .ok_or("missing final LF")?
        .split('\n');
    let header = format!("{COMMON}{suffix}").replace(' ', "\t");
    if lines.next() != Some(&header) {
        return Err("wrong prefix columns".into());
    }
    let width = header.split('\t').count();
    let mut result = Rows::new();
    for line in lines {
        let fields = line.split('\t').collect::<Vec<_>>();
        if fields.len() != width
            || result.len() >= 100_000
            || result.insert(number(fields[4])?, fields).is_some()
        {
            return Err("malformed or repeated prefix".into());
        }
    }
    Ok(result)
}

fn passive(base: &str, augmented: &str) -> Result<BTreeMap<u64, u64>> {
    let mut local = BTreeMap::from([(0, 0)]);
    let mut rows = augmented
        .strip_suffix('\n')
        .ok_or("truncated local-returns")?
        .split('\n');
    for (i, b) in base.lines().enumerate() {
        let (raw, value) = rows
            .next()
            .and_then(|r| r.rsplit_once('\t'))
            .ok_or("missing local reading")?;
        if raw != b || (i == 0 && value != "local_returns") {
            return Err("changed recurrence in local read".into());
        }
        if i != 0 {
            let id = number(b.split('\t').nth(4).ok_or("missing id")?)?;
            if local.insert(id, number(value)?).is_some() {
                return Err("repeated local reading".into());
            }
        }
    }
    if rows.next().is_some() {
        return Err("extra local reading".into());
    }
    Ok(local)
}

fn clip(view: &View, key: &str) -> Result<Selection> {
    view.projections
        .iter()
        .find_map(|(name, kind)| match kind {
            Bip(s) if name == key => Some(*s),
            _ => None,
        })
        .ok_or_else(|| format!("missing clip {key}"))
}

// Word order is independent of event IDs. For this reader the primitive
// token alphabet is +1..+4, -1..-4, structural hinge, then extra dwell.
fn ordinals(events: &[tree::Event]) -> Result<BTreeMap<u64, u64>> {
    let mut words = BTreeMap::from([(0, Vec::new())]);
    let mut sorted = vec![];
    for e in events {
        let mut word = words
            .get(&e.parent)
            .ok_or("missing preceding word")?
            .clone();
        word.push(digit(&e.token)?);
        sorted.push((e.k, word.clone(), e.id));
        words.insert(e.id, word);
    }
    sorted.sort_unstable();
    Ok(sorted
        .into_iter()
        .enumerate()
        .map(|(i, (_, _, id))| (id, i as u64))
        .collect())
}

struct Frame {
    setup: Setup,
    view: View,
    domain: u16,
}
impl Frame {
    fn parse(code: &str) -> Result<Self> {
        let (setup, view) = compile(code)?;
        let domain = setup
            .domain
            .as_deref()
            .map(scene::vertices)
            .transpose()?
            .unwrap_or(u16::MAX);
        Ok(Self {
            setup,
            view,
            domain,
        })
    }
    fn events(&self, rows: &Rows<'_>) -> Result<Vec<tree::Event>> {
        let mut events = Vec::new();
        let anchor = format!("{:02o}_8", self.setup.anchor.raw());
        let end = self.view.window.end() as u64;
        for (&id, row) in rows {
            let k = number(row[3])?;
            let parent = number(row[5])?;
            let d = digit(row[6])? as u64;
            let (before, after) = (vertex(row[7])?, vertex(row[8])?);
            let (tip, bip, flip) = (number(row[11])?, number(row[12])?, number(row[13])?);
            let dt = if d > 8 { 0 } else { 1 << ((d - 1) % 4) };
            if row[0] != anchor
                || row[1] != self.view.scope
                || row[2] != self.setup.owner
                || !(1..=end).contains(&k)
                || parent.checked_mul(11).and_then(|p| p.checked_add(d)) != Some(id)
                || before ^ after != dt
                || self.domain & (1 << before) == 0
                || self.domain & (1 << after) == 0
                || flip > bip
                || bip > tip
                || tip > 1
                || (tip == 1 && d > 8)
                || (tip == 0 && (row[9] != "0" || row[10] != "0"))
            {
                return Err(format!("invalid prefix {id}"));
            }
            if k == 1 {
                if parent != 0 || before != 0 || row[6] != format!("{:+}", self.setup.signed) {
                    return Err("wrong seed".into());
                }
            } else {
                let prior = rows.get(&parent).ok_or("missing parent")?;
                if number(prior[3])? != k - 1 || prior[8] != row[7] {
                    return Err("disconnected prefix".into());
                }
            }
            events.push(tree::Event {
                k: k as usize,
                id,
                parent,
                token: row[6].into(),
                before: row[7].into(),
                after: row[8].into(),
                tip: tip as u8,
                bip: bip as u8,
                flip: flip as u8,
            });
        }
        if events.last().map(|e| e.k as u64) != Some(end) {
            return Err("incomplete prefix horizon".into());
        }
        Ok(events)
    }
    fn seal(&self, row: &Row<'_>) -> Result<String> {
        let trace = format!(
            "AO/return/v1/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}",
            self.setup.anchor.raw(),
            self.view.scope,
            self.setup.owner,
            self.domain,
            self.setup.signed,
            row[9],
            row[10],
            row[4],
            vertex(row[8])?,
            row[15]
        );
        Ok(sha256_hex(&sha256_bytes(trace.as_bytes())))
    }
}

fn history<'a>(rows: &'a Rows<'a>, mut id: u64) -> Result<Vec<&'a Row<'a>>> {
    let mut path = Vec::new();
    while id != 0 {
        let row = rows.get(&id).ok_or("missing ancestor")?;
        path.push(row);
        id = number(row[5])?;
    }
    path.reverse();
    Ok(path)
}

fn signs(frame: Frame, rows: Rows<'_>) -> Result<Table> {
    let [pattern] = &frame.view.readings[..] else {
        return Err("expected one sign read".into());
    };
    let events = frame.events(&rows)?;
    let ord = ordinals(&events)?;
    let mut table = Table::with(&[
        ("k", Number),
        ("id", Id),
        ("ordinal", Number),
        ("projected", Number),
        ("grammar", Number),
        ("tip", Number),
        ("dwell", Number),
        ("traversals", Number),
    ]);
    for e in &events {
        let path = history(&rows, e.id)?;
        let word = path.iter().map(|r| r[6]).collect::<Vec<_>>();
        let projected = e.k >= 3
            && word[1] == "0_H"
            && (pattern.extra_dwell || e.k == 3)
            && word[2..e.k - 1].iter().all(|&w| w == "0_D")
            && e.before != e.after
            && ((word[0].as_bytes()[0] != e.token.as_bytes()[0]) == pattern.mirror);
        table.rows.push(vec![
            n(e.k as u64),
            label(&rows[&e.id][4]),
            n(ord[&e.id]),
            n(number(rows[&e.id][14])?),
            flag(projected),
            n(e.tip.into()),
            n(word.iter().filter(|&&t| t == "0_D").count() as u64),
            n(path.iter().filter(|r| r[7] != r[8]).count() as u64),
        ]);
    }
    Ok(table)
}

fn recurrence(
    reader: &mut Reader<'_>,
    frame: Frame,
    overlap: Frame,
    rows: Rows<'_>,
    clips: Rows<'_>,
    local: BTreeMap<u64, u64>,
) -> Result<()> {
    if frame.setup != overlap.setup
        || frame.view.scope != overlap.view.scope
        || frame.view.window != overlap.view.window
        || rows.len() != clips.len()
    {
        return Err("different §2 and §4 preparations".into());
    }
    let tail = clip(&frame.view, "L")?;
    let a = clip(&overlap.view, "A")?;
    let b = clip(&overlap.view, "B")?;
    let union = clip(&overlap.view, "U")?;
    for k in 1..=frame.view.window.end() {
        if union.contains(k) != (a.contains(k) || b.contains(k)) {
            return Err("different declared union".into());
        }
    }
    let events = frame.events(&rows)?;
    let ord = ordinals(&events)?;
    let mut readings = Table::with(&[
        ("id", Id),
        ("seal", Id),
        ("dwell", Number),
        ("traversals", Number),
        ("parity", Number),
        ("phase", Number),
        ("previous", Id),
        ("gap", Number),
        ("opening", Number),
        ("axis", Number),
        ("ordinal", Number),
        ("tail", Number),
        ("left", Number),
        ("right", Number),
        ("whole", Number),
        ("inTail", Number),
        ("inA", Number),
        ("inB", Number),
    ]);
    let mut retained = Table::with(&[
        ("id", Id),
        ("ordinal", Number),
        ("priorToken", Token),
        ("priorTip", Number),
        ("priorBip", Number),
        ("priorFlip", Number),
        ("priorPhase", Number),
        ("priorEvents", Number),
        ("certificates", Path),
        ("lastLeg", Token),
        ("local", Number),
        ("beforeLeg", Number),
    ]);
    let mut seals = BTreeSet::new();
    for e in &events {
        let row = &rows[&e.id];
        let other = clips.get(&e.id).ok_or("missing overlap occurrence")?;
        if row[..18] != other[..18] || row[19..24] != other[18..23] {
            return Err(format!("different overlap history at {}", e.id));
        }
        let path = history(&rows, e.id)?;
        let prefix = &path[..e.k - 1];
        let prior = prefix
            .iter()
            .copied()
            .filter(|p| p[11] == "1")
            .collect::<Vec<_>>();
        let delta = local[&e.id]
            .checked_sub(local[&e.parent])
            .ok_or("decreasing local read")?;
        if !(u64::from(e.tip)..=1).contains(&delta) || (e.before == e.after && delta != 0) {
            return Err("unbound local return".into());
        }
        if let Some(parent) = prefix.last() {
            let leg = prefix
                .iter()
                .rev()
                .find(|p| p[7] != p[8])
                .ok_or("no prior traversal")?;
            let ids = prior.iter().map(|p| p[4]).collect::<Vec<_>>().join(",");
            retained.rows.push(vec![
                label(row[4]),
                n(ord[&e.id]),
                label(parent[6]),
                n(number(parent[11])?),
                n(number(parent[12])?),
                n(number(parent[13])?),
                n(number(parent[17])?),
                n(prior.len() as u64),
                label(&ids),
                label(leg[6]),
                n(local[&e.parent]),
                n(local[&number(leg[5])?]),
            ]);
        }
        let phase = number(row[17])?;
        if phase != prior.len() as u64 + u64::from(e.tip)
            || (e.bip == 1) != (e.tip == 1 && !prior.is_empty())
            || row[19] != row[12]
            || row[23] != row[12]
            || row[22] != if phase >= 2 { prior[0][4] } else { "-" }
        {
            return Err("inconsistent phase or origin".into());
        }
        // Audit all clips independently by certificate membership on this
        // lineage. The a|Ω plan selects the eligible branch and intersection.
        let count = |selection: Selection| -> u64 {
            path.iter()
                .enumerate()
                .filter(|(i, p)| p[12] == "1" && selection.contains(*i as i64 + 1))
                .count() as u64
        };
        if [
            number(row[24])?,
            number(other[23])?,
            number(other[24])?,
            number(other[25])?,
        ] != [count(tail), count(a), count(b), count(union)]
        {
            return Err(format!("invalid clip at {}", e.id));
        }
        if e.tip == 0 {
            if row[14..17] != ["-", "-", "-"] || row[18] != "0" || row[20..22] != ["-", "-"] {
                return Err("certificate on a non-tip".into());
            }
            continue;
        }
        let from = prefix
            .iter()
            .position(|r| r[4] == row[9])
            .ok_or("unbound opening")?;
        let start = prefix[from];
        let dwell = number(row[15])?;
        let traversals = number(row[16])?;
        if from + 2 > prefix.len()
            || prefix[from + 1][4] != row[10]
            || prefix[from + 1][6] != "0_H"
            || prefix[from + 2..].iter().any(|r| r[6] != "0_D")
            || dwell != (prefix.len() - from - 2) as u64
            || start[7] == start[8]
            || start[7] != row[8]
            || start[6].as_bytes()[0] == row[6].as_bytes()[0]
            || traversals != path[from..].iter().filter(|r| r[7] != r[8]).count() as u64
            || number(row[18])? != u64::from(traversals == 2)
            || row[14] != frame.seal(row)?
            || !seals.insert(row[14])
        {
            return Err(format!("bad native seal or support at {}", e.id));
        }
        let k = e.k as i64;
        let gap = if let Some(previous) = prior.last() {
            let gap = e.k as u64 - number(previous[3])?;
            if row[20] != previous[4] || number(row[21])? != gap {
                return Err("wrong prior completion".into());
            }
            gap
        } else {
            if row[20..22] != ["-", "-"] {
                return Err("gap at origin".into());
            }
            0
        };
        let opening = start[6].parse::<i8>().map_err(|_| "invalid opening")?;
        readings.rows.push(vec![
            label(row[4]),
            label(row[14]),
            n(dwell),
            n(traversals),
            n(dwell % 2),
            n(phase),
            label(row[20]),
            n(gap),
            Cell::num(opening.signum().into()),
            n(opening.unsigned_abs().into()),
            n(ord[&e.id]),
            n(number(row[24])?),
            n(number(other[23])?),
            n(number(other[24])?),
            n(number(other[25])?),
            flag(tail.contains(k)),
            flag(a.contains(k)),
            flag(b.contains(k)),
        ]);
    }
    let (occurrences, ancestry) = Table::native(events);
    reader.bind("occurrences", occurrences, "recurrence.tsv")?;
    reader.bind("ancestry", ancestry, "recurrence parent closure")?;
    reader.bind(
        "readings",
        readings,
        "recurrence.tsv and overlap.tsv by event and seal",
    )?;
    reader.bind("retained", retained, "localReturns.tsv prior lineage")
}

fn transition(log: &str) -> Result<Table> {
    let horizon = log
        .lines()
        .skip(1)
        .map(|r| {
            r.split('\t')
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
        })
        .max()
        .ok_or("empty transition")?;
    let events = tree::validate(log, horizon)?;
    let ord = ordinals(&events)?;
    let (mut table, _) = Table::native(events);
    table.columns.push(("ordinal".into(), Number));
    for r in &mut table.rows {
        r.push(n(ord[&number(&r[1].to_string())?]))
    }
    Ok(table)
}

pub(crate) fn facts(dir: &Path) -> Result<BTreeMap<String, i128>> {
    let load = |name: &str| fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let mut reader = Reader {
        source: "",
        tables: Tables::new(),
        facts: BTreeMap::new(),
        studied: BTreeSet::new(),
        evidence: "scope\treturns\n".to_string(),
        cells: 0,
    };
    reader.bind(
        "signs",
        signs(
            Frame::parse(&load("distinction.ao")?)?,
            read_table(&load("distinction.tsv")?, MONON)?,
        )?,
        "distinction.tsv",
    )?;
    let base = load("recurrence.tsv")?;
    recurrence(
        &mut reader,
        Frame::parse(&load("recurrence.ao")?)?,
        Frame::parse(&load("overlap.ao")?)?,
        read_table(&base, WAVE)?,
        read_table(&load("overlap.tsv")?, CLIPS)?,
        passive(&base, &load("localReturns.tsv")?)?,
    )?;
    reader.bind(
        "transition",
        transition(&load("transition.tsv")?)?,
        "transition.tsv",
    )?;
    let mut program = lines(PLAN);
    if program.next().map(|(_, s)| s) != Some("scope returns") {
        return Err("expected scope returns".into());
    }
    let mut closed = false;
    for (i, line) in program {
        if closed {
            return Err("trailing material".into());
        }
        if line == "end" {
            closed = true;
            continue;
        }
        reader
            .read(&line.split_ascii_whitespace().collect::<Vec<_>>())
            .map_err(|e| format!("returns.ao line {i} ({line}): {e}"))?;
    }
    if !closed {
        return Err("unclosed returns".into());
    }
    fs::write(dir.join("returns.read.tsv"), &reader.evidence).map_err(|e| e.to_string())?;
    reader
        .facts
        .into_iter()
        .map(|(k, v)| Ok((k, v.as_int()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_local_counts_cannot_change_a_column() {
        let base = "anchor\tscope\towner\tk\tid\n00_8\tB1\td\t1\t1\n";
        let extended = "anchor\tscope\towner\tk\tid\tlocal_returns\n00_8\tB1\td\t1\t1\t0\n";
        assert_eq!(passive(base, extended).unwrap()[&1], 0);
        assert!(passive(base, &extended.replace("B1", "B2")).is_err());
        assert!(passive(base, &format!("{extended}extra\n")).is_err());
    }

    #[test]
    fn matched_word_order_survives_occurrence_renaming() {
        let log="k\tid\tparent\ttoken\tbefore\tafter\ttip\tbip\tflip\n1\t90\t0\t+1\t0000\t0001\t0\t0\t0\n2\t4\t90\t-2\t0001\t0011\t0\t0\t0\n2\t8\t90\t+2\t0001\t0011\t0\t0\t0\n";
        let rows = transition(log).unwrap();
        let rank = rows.index("ordinal").unwrap();
        assert_eq!(rows.rows[1][rank], n(2));
        assert_eq!(rows.rows[2][rank], n(1));
    }
}
