//! Only read from the already evaluated relation graph. These operations
//! have no access to gate admission or to the active fabric.
use super::{chart, incidence, lines, lookup, movement, Reader, Result, Table};
use std::collections::{BTreeMap, BTreeSet};

const VIEWS: &[(&str, &str)] = &[
    ("points", "vertex x y"),
    ("scaffold", "region vertex axis"),
    ("marks", "id cx cy scale tx ty paths"),
    ("origins", "k path before x y expression direct"),
    ("labels", "k path after x y letter direct terminal"),
    ("regions", "region vertex"),
    ("inside", "k region id side across"),
    (
        "balance",
        "k region ends divergence exits boundary legs cancelled",
    ),
];

// A successful read may omit exposures that an interactive view needs.
// Refuse the incomplete subscription before publishing a new revision.
pub(super) fn validate_plan(plan: &str) -> Result<()> {
    for spec in [
        "events k id parent token before after tip bip flip",
        "forms k path expression direct degree total",
        "orientedForms k path net",
        "laws k path after children degree direct suffixes total terminal",
        "equivalence k path terminalForm immediateForm",
    ] {
        let name = spec.split_whitespace().next().unwrap();
        let mut found = false;
        for (_, line) in lines(plan) {
            let mut fields = line.split_whitespace();
            if fields.next() != Some("observe") || fields.next() != Some(name) {
                continue;
            }
            if found || fields.ne(spec.split_whitespace().skip(1)) {
                return Err(format!("ambiguous or changed observation {name}"));
            }
            found = true;
        }
        if !found {
            return Err(format!("missing observation {name}"));
        }
    }
    Ok(())
}

pub(super) fn render(mut reader: Reader<'_>, layout: &str) -> Result<(String, String)> {
    let receipt = std::mem::take(&mut reader.evidence);
    let mut rows = lines(layout);
    const MOVING: &[(&str, &str)] = &[
        ("route", "k prior next"),
        ("transport", "k prior next before after multiplicity departure arrival admitted crossing sweep relative"),
        ("motion", "k prior next population crossing sweep relative exterior"),
        ("trail", "id initial final crossing sweep relative"),
        ("supply", "channel ordinal amount"),
        ("controlRegion", "vertex was now"),
        ("control", "crossing sweep shed outward"),
    ];
    let extra = match rows.next().map(|(_, l)| l) {
        Some("scope atlas") => &[][..],
        Some("scope atlas moving") => MOVING,
        _ => return Err("expected scope atlas or scope atlas moving".into()),
    };
    let mut route = false;
    chart::bind(&mut reader)?;
    let mut published = BTreeSet::new();
    let mut closed = false;
    let mut radix = None;
    for (i, line) in rows {
        if closed || i > 256 || line.len() > 2048 {
            return Err(format!("unexpected view material at line {i}"));
        }
        let parts = line.split_whitespace().collect::<Vec<_>>();
        match parts.as_slice() {
            ["relation", name, "=", input, "nest", args @ ..] => {
                if radix.is_some()
                    || *input != "events"
                    || *name != "addresses"
                    || !args.starts_with(&["points", "by", "path", "after"])
                {
                    return Err("expected one nest over events".into());
                }
                let nested = chart::nest(lookup(&reader.tables, input)?, &reader.tables, args)?;
                radix = args.last().copied();
                reader.bind(name, nested, &parts[3..].join(" "))?;
            }
            ["relation", "incidences", "=", "events", "orient", "regions"] => {
                incidence::bind(&mut reader)?;
                incidence::verify(&reader)?;
            }
            ["move", "route", "through", centres @ ..] if !extra.is_empty() && !route => {
                movement::bind(&mut reader, centres)?;
                route = true;
            }
            ["observe", name, fields @ ..] => {
                if !published.insert(*name)
                    || !VIEWS
                        .iter()
                        .chain(extra)
                        .any(|(n, f)| n == name && *f == fields.join(" "))
                {
                    return Err(format!("bad or duplicate atlas projection {name}"));
                }
                reader.read(&parts)?;
            }
            ["relation", ..] | ["check", ..] => reader
                .read(&parts)
                .map_err(|e| format!("view line {i}: {e}"))?,
            ["end"] => closed = true,
            _ => return Err(format!("unsupported view operation at {i}")),
        }
        if reader.evidence.len() > 8 * 1024 * 1024 {
            return Err("view receipt limit".into());
        }
    }
    if !closed || published.len() != VIEWS.len() + extra.len() || route == extra.is_empty() {
        return Err("incomplete atlas".into());
    }
    verify(&reader)?;
    if route {
        movement::verify(&reader)?;
    }
    Ok((
        receipt,
        format!(
            "radix\t{}\n{}",
            radix.ok_or("missing address relation")?,
            reader.evidence
        ),
    ))
}

fn entries(t: &Table, keys: &str, values: &str) -> Result<BTreeMap<Vec<String>, Vec<String>>> {
    let cols = |s: &str| t.indices(&s.split_whitespace().collect::<Vec<_>>());
    let (ks, vs) = (cols(keys)?, cols(values)?);
    let mut out = BTreeMap::new();
    for row in &t.rows {
        if out
            .insert(super::key(row, &ks), super::key(row, &vs))
            .is_some()
        {
            return Err("duplicate view key".into());
        }
    }
    Ok(out)
}
fn verify(r: &Reader<'_>) -> Result<()> {
    let t = |name: &str| lookup(&r.tables, name);
    let horizon = t("window")?.one("end")?.1.value()?.as_int()?;
    let n = t("events")?.rows.len();
    let require = |name: &str, size: usize| -> Result<()> {
        if t(name)?.rows.len() != size {
            return Err(format!("incomplete {name}"));
        }
        Ok(())
    };
    require("points", 16)?;
    require("scaffold", 32)?;
    require("incidences", 32 * n)?;
    require("balance", 16 * horizon as usize)?;
    let scaffold = entries(t("scaffold")?, "region vertex", "axis")?;
    let support = entries(t("distances")?, "region vertex", "axis")?;
    if scaffold
        .iter()
        .any(|(k, v)| k[0] >= k[1] || v[0] == "0" || support.get(k) != Some(v))
    {
        return Err("invalid Q4 scaffold".into());
    }
    let points = entries(t("points")?, "vertex", "x y")?;
    for (name, base, path, key, values) in [
        (
            "origins",
            "forms",
            "before",
            "k path",
            "before expression direct",
        ),
        ("labels", "laws", "after", "k path after", "direct terminal"),
    ] {
        if entries(t(name)?, key, values)? != entries(t(base)?, key, values)? {
            return Err(format!("changed {base}"));
        }
        let table = t(name)?;
        let site = table.index(path)?;
        let xy = table.indices(&["x", "y"])?;
        for row in &table.rows {
            if points.get(&vec![row[site].to_string()]) != Some(&super::key(row, &xy)) {
                return Err("unlinked chart anchor".into());
            }
        }
    }
    if entries(t("marks")?, "id", "paths")? != entries(t("weighted")?, "id", "paths")?
        || entries(t("marks")?, "id", "cx cy scale tx ty")?
            != entries(t("addresses")?, "id", "cx cy scale tx ty")?
        || entries(t("labels")?, "k path after", "letter")?
            .iter()
            .any({
                let cells = entries(t("cells")?, "k path after", "letter")?;
                move |(k, v)| cells.get(k) != Some(v)
            })
    {
        return Err("changed history anchors".into());
    }
    let b = t("balance")?;
    let sums = entries(
        b,
        "k region",
        "ends divergence exits boundary legs cancelled",
    )?;
    let mut expected = BTreeMap::new();
    let mut legs = entries(t("inside")?, "k region id side", "across")?;
    for ev in &t("incidences")?.rows {
        let q = expected
            .entry(super::key(ev, &[0, 1]))
            .or_insert([0i128; 6]);
        if ev[5].value()?.as_int()? == 0 {
            continue;
        }
        if legs.remove(&super::key(ev, &[0, 1, 2, 4])) != Some(super::key(ev, &[6])) {
            return Err("unverified interior incidence".into());
        }
        let side = ev[4].value()?.as_int()?;
        q[0] += 1;
        q[1] += side;
        let i = if ev[6].value()?.as_int()? == 1 { 2 } else { 4 };
        q[i] += 1;
        q[i + 1] += side;
    }
    if !legs.is_empty() {
        return Err("unmatched incidence".into());
    }
    for (k, v) in expected {
        if sums.get(&k) != Some(&v.map(|x| x.to_string()).to_vec()) {
            return Err("boundary projection disagrees with witnesses".into());
        }
    }
    Ok(())
}
