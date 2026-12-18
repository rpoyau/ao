//! Import only the current, validated producer ledgers. ID namespaces
//! distinguish equal ordinal strings emitted by independent declarations.
use super::super::{tree, Cell, Kind, Kind::*, Result, Table, Tables};
use std::{collections::BTreeMap, fs, path::Path as Dir};

fn load(dir: &Dir, name: &str) -> Result<String> {
    fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"))
}

pub(super) fn table(
    spec: &[(&str, Kind)],
    rows: impl IntoIterator<Item = Vec<String>>,
    namespace: &str,
) -> Result<Table> {
    let mut t = Table::with(spec);
    for row in rows {
        if row.len() != spec.len() {
            return Err(format!("incomplete {namespace} row"));
        }
        let mut cells = Vec::new();
        for ((field, kind), s) in spec.iter().zip(row) {
            let cell = match *kind {
                Number => Cell::num(
                    s.parse::<i128>()
                        .map_err(|_| format!("{namespace} {field} expects a count"))?,
                ),
                Id => Cell::Label(format!("{namespace}/{s}")),
                _ => Cell::Label(s),
            };
            cells.push(cell)
        }
        t.rows.push(cells);
    }
    if t.rows.is_empty() {
        return Err(format!("empty {namespace} ledger"));
    }
    Ok(t)
}

fn rows(log: &str, tag: &str) -> Vec<Vec<String>> {
    log.lines()
        .filter_map(|line| {
            let (prefix, rest) = line.split_once('\t')?;
            (prefix == tag).then(|| rest.split('\t').map(str::to_owned).collect())
        })
        .collect()
}

fn qualify(t: &mut Table, namespace: &str) {
    for row in &mut t.rows {
        for ((_, k), cell) in t.columns.iter().zip(row) {
            if *k == Id {
                *cell = Cell::Label(format!("{namespace}/{cell}"))
            }
        }
    }
}

// These rows have already passed the R05 checks for seals, return windows,
// retained legs and agreement with the passive local return observer.
fn recurrence(t: &mut Tables, log: &str) -> Result<()> {
    let mut ancestors = BTreeMap::<&str, Vec<String>>::new();
    let mut links = vec![];
    let mut events = vec![];
    let mut source = vec![];
    for line in log.lines().skip(1) {
        let r = line.split('\t').collect::<Vec<_>>();
        if r.len() != 25 {
            return Err("bad recurrence ledger".into());
        }
        if source.is_empty() {
            source = r[..3].iter().map(|s| s.to_string()).collect::<Vec<_>>()
        }
        if source != r[..3] {
            return Err("mixed recurrence owners".into());
        }
        let mut chain = if r[5] == "0" {
            vec![]
        } else {
            ancestors
                .get(r[5])
                .ok_or("missing recurrence parent")?
                .clone()
        };
        chain.push(r[4].to_string());
        if chain.len().to_string() != r[3] {
            return Err("disconnected recurrence".into());
        }
        for a in &chain {
            links.push(vec![r[4].to_string(), a.clone()])
        }
        if ancestors.insert(r[4], chain).is_some() {
            return Err("duplicate recurrence id".into());
        }
        let sign = match r[6].as_bytes().first() {
            Some(b'+') => "1",
            Some(b'-') => "-1",
            _ => "0",
        };
        let count = |s| if s == "-" { "0" } else { s };
        events.push(
            [
                r[3],
                r[4],
                r[5],
                r[6],
                sign,
                r[7],
                r[8],
                r[11],
                r[12],
                r[13],
                r[9],
                r[10],
                count(r[15]),
                count(r[16]),
                r[17],
                r[20],
                r[14],
            ]
            .map(str::to_owned)
            .to_vec(),
        );
    }
    let digits = source
        .first()
        .and_then(|s| s.strip_suffix("_8"))
        .ok_or("octal receiver address")?
        .as_bytes()
        .to_vec();
    if digits.len() != 2 || !digits.iter().all(|n| matches!(n, b'0'..=b'7')) {
        return Err("expected two octal digits".into());
    }
    source.extend(digits.iter().map(|d| (d - b'0').to_string()));
    t.insert(
        "receiver".into(),
        table(
            &[
                ("anchor", Channel),
                ("scope", Channel),
                ("owner", Channel),
                ("outerDigit", Number),
                ("innerDigit", Number),
            ],
            [source],
            "receiver",
        )?,
    );
    t.insert(
        "occurrences".into(),
        table(
            &[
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
                ("start", Id),
                ("hinge", Id),
                ("dwell", Number),
                ("traversals", Number),
                ("phase", Number),
                ("previous", Id),
                ("seal", Id),
            ],
            events,
            "recurrence",
        )?,
    );
    t.insert(
        "occurrenceAncestry".into(),
        table(&[("id", Id), ("ancestor", Id)], links, "recurrence")?,
    );
    Ok(())
}
pub(super) fn bind(dir: &Dir, end: usize) -> Result<Tables> {
    let mut t = Tables::new();
    let (mut events, mut ancestry) =
        Table::native(tree::validate(&load(dir, "transition.tsv")?, end)?);
    qualify(&mut events, "transition");
    qualify(&mut ancestry, "transition");
    t.insert("events".into(), events);
    t.insert("ancestry".into(), ancestry);
    let motion = load(dir, "transport.read.tsv")?;
    t.insert(
        "passages".into(),
        table(
            &[
                ("k", Number),
                ("region", Channel),
                ("id", Id),
                ("before", Vertex),
                ("after", Vertex),
                ("departure", Number),
                ("arrival", Number),
                ("admitted", Number),
                ("crossing", Number),
                ("sweep", Number),
                ("outward", Number),
            ],
            rows(&motion, "passage"),
            "motion",
        )?,
    );
    t.insert(
        "ends".into(),
        table(
            &[
                ("k", Number),
                ("region", Channel),
                ("id", Id),
                ("vertex", Vertex),
                ("side", Number),
                ("inside", Number),
                ("across", Number),
            ],
            rows(&motion, "incidences"),
            "motion",
        )?,
    );
    for row in rows(&motion, "balance") {
        let name = row.get(1).ok_or("region")?.clone();
        if !matches!(name.as_str(), "moving" | "exterior" | "core" | "system") {
            return Err("unexpected region".into());
        }
        t.insert(
            name.clone(),
            table(&[("region", Channel)], [vec![name]], "regions")?,
        );
    }
    let tips = load(dir, "contact.tips.tsv")?;
    for name in ["leftTips", "rightTips"] {
        t.insert(
            name.into(),
            table(
                &[("row", Number), ("tip", Number), ("span", Number)],
                rows(&tips, name),
                "contact",
            )?,
        );
    }
    let read = load(dir, "measures.read.tsv")?;
    t.insert(
        "meeting".into(),
        table(
            &[
                ("row", Number),
                ("k", Number),
                ("left", Path),
                ("right", Path),
                ("contacts", Number),
                ("beatsA", Number),
                ("beatsB", Number),
                ("pressure", Number),
                ("lag", Number),
                ("attention", Number),
                ("applied", Number),
                ("before", Number),
                ("after", Number),
            ],
            rows(&read, "meeting"),
            "contact",
        )?,
    );
    t.insert(
        "proposals".into(),
        table(
            &[
                ("map", Id),
                ("id", Id),
                ("k", Number),
                ("leftId", Id),
                ("rightId", Id),
                ("endCut", Number),
                ("vertex", Number),
                ("returned", Number),
            ],
            rows(&read, "proposals"),
            "folds",
        )?,
    );
    t.insert(
        "upperRows".into(),
        table(
            &[
                ("map", Id),
                ("k", Number),
                ("attempts", Number),
                ("closed", Number),
                ("open", Number),
            ],
            rows(&read, "upperRows"),
            "tower",
        )?,
    );
    let mut operands = vec![];
    let mut times = vec![];
    for line in load(dir, "folds.tsv")?.lines().skip(1) {
        let f = line.split(',').collect::<Vec<_>>();
        if f.len() != 23 {
            return Err("fold row".into());
        }
        let mut trace = [1, 0, 12, 15, 16, 17, 18, 19, 20]
            .map(|n: usize| f[n].to_owned())
            .to_vec();
        for word in [f[6], f[7]] {
            trace.push(
                match word.as_bytes().first() {
                    Some(b'+') => "1",
                    Some(b'-') => "-1",
                    _ => return Err("unsigned opening in fold word".into()),
                }
                .into(),
            );
        }
        times.push(trace);
        operands.push(
            [f[1], f[0], f[6], f[7], f[8], f[9]]
                .map(str::to_owned)
                .to_vec(),
        );
    }
    t.insert(
        "operands".into(),
        table(
            &[
                ("map", Id),
                ("id", Id),
                ("leftWord", Path),
                ("rightWord", Path),
                ("leftAxis", Channel),
                ("rightAxis", Channel),
            ],
            operands,
            "folds",
        )?,
    );
    t.insert(
        "foldTimes".into(),
        table(
            &[
                ("map", Id),
                ("id", Id),
                ("pressure", Number),
                ("emitA", Number),
                ("emitB", Number),
                ("receiveA", Number),
                ("receiveB", Number),
                ("hinge", Number),
                ("endCut", Number),
                ("leftOpening", Number),
                ("rightOpening", Number),
            ],
            times,
            "folds",
        )?,
    );
    t.insert(
        "towerMaps".into(),
        table(
            &[("map", Id), ("ownerA", Id), ("ownerB", Id), ("outer", Id)],
            rows(&load(dir, "tower.maps.tsv")?, "lifts"),
            "tower",
        )?,
    );
    t.insert(
        "bench".into(),
        table(
            &[
                ("cost", Number),
                ("horizon", Number),
                ("alternatives", Number),
                ("delivered", Number),
            ],
            rows(&load(dir, "port.tsv")?, "bench"),
            "delivery",
        )?,
    );
    let read = load(dir, "returns.read.tsv")?;
    t.insert(
        "history".into(),
        table(
            &[
                ("k", Number),
                ("id", Id),
                ("seal", Id),
                ("previous", Id),
                ("phase", Number),
                ("gap", Number),
                ("opening", Number),
                ("dwell", Number),
                ("bip", Number),
                ("flip", Number),
            ],
            rows(&read, "history"),
            "recurrence",
        )?,
    );
    recurrence(&mut t, &load(dir, "recurrence.tsv")?)?;
    let mut port = vec![];
    for r in rows(&load(dir, "port.tsv")?, "receipt") {
        if r.len() != 17 {
            return Err("port width".into());
        }
        port.push(
            [3, 4, 8, 0, 7, 9, 13, 6, 1, 2, 5, 10, 12, 16]
                .map(|i: usize| r[i].clone())
                .to_vec(),
        );
    }
    t.insert(
        "delivery".into(),
        table(
            &[
                ("issued", Number),
                ("received", Number),
                ("amount", Number),
                ("branch", Number),
                ("pressure", Number),
                ("postCut", Number),
                ("sender", Number),
                ("recipient", Number),
                ("firstCut", Number),
                ("endCut", Number),
                ("route", Channel),
                ("post", Vertex),
                ("boundary", Channel),
                ("digest", Id),
            ],
            port,
            "delivery",
        )?,
    );
    let ring = include_str!("../../../../../manual1/gates/ring.ao");
    let (bins, geometry) = crate::gates::measure(ring)?;
    let g = geometry.map(|x| x.to_string()).to_vec();
    fs::write(dir.join("ring.ao"), ring).map_err(|e| e.to_string())?;
    fs::write(
        dir.join("screen.tsv"),
        format!(
            "lowCut\thighCut\toffsetA\toffsetB\tfirstBin\tfinalBin\n{}\n",
            g.join("\t")
        ),
    )
    .map_err(|e| e.to_string())?;
    t.insert(
        "screen".into(),
        table(
            &[
                ("lowCut", Number),
                ("highCut", Number),
                ("offsetA", Number),
                ("offsetB", Number),
                ("firstBin", Number),
                ("finalBin", Number),
            ],
            [g],
            "screen",
        )?,
    );
    let mut gates = String::from("bin,single,independent,cross,coupled\n");
    for b in bins {
        gates.push_str(&format!(
            "{},{},{},{},{}\n",
            b.bin, b.single, b.baseline, b.cross, b.coupled
        ))
    }
    fs::write(dir.join("gates.csv"), &gates).map_err(|e| e.to_string())?;
    let g = gates
        .strip_prefix("bin,single,independent,cross,coupled\n")
        .ok_or("gates schema")?;
    t.insert(
        "gates".into(),
        table(
            &[
                ("bin", Number),
                ("single", Number),
                ("independent", Number),
                ("cross", Number),
                ("coupled", Number),
            ],
            g.lines().map(|l| l.split(',').map(str::to_owned).collect()),
            "ring",
        )?,
    );
    Ok(t)
}
