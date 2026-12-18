//! Link the published equation blocks to executable a|Ω plans. Byte
//! bindings protect the meaning of a key across edits to its display,
//! including unnumbered blocks and the shared macro definitions.
use super::{array, quote, save, Block, Facts, Result};
use crate::reading::derive::{execute, Inputs, Reading};
use ao_target_x86_64::{sha256_bytes, sha256_hex};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
};

macro_rules! sections {
    ($($name:literal),+)=>{ &[$(($name,include_str!(concat!("../../../../main/book/r07/",$name,".ao")))),+] };
}
const SECTIONS: &[(&str, &str)] =
    sections!("origin", "wave", "flux", "shed", "spectral", "observer", "appendix");
const PINS: &str = include_str!("../../../../main/book/r06/bindings.tsv");

pub(super) fn paths(folder: Option<&str>) -> Result<Vec<String>> {
    let Some(dir) = folder else { return Ok(vec![]) };
    SECTIONS
        .iter()
        .map(|(name, _)| {
            Path::new(dir)
                .join(format!("{name}.ao"))
                .into_os_string()
                .into_string()
                .map_err(|_| "expected UTF-8 plan path".to_string())
        })
        .collect()
}

fn join(set: &BTreeSet<String>) -> String {
    set.iter().cloned().collect::<Vec<_>>().join(",")
}
fn string_list(set: &BTreeSet<String>) -> String {
    array(&set.iter().map(|s| s.as_str()).collect::<Vec<_>>())
}
pub(super) fn json(r: &Reading, prior: &str, reach: &str) -> String {
    let results = r
        .results
        .iter()
        .map(|(statement, result)| array(&[statement, result]))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"prior":"{prior}","reach":"{reach}","id":{},"scope":{},"basis":{},"name":{},"premise":{},"limit":{},"code":{},"checks":{},"uses":{},"sources":{},"results":[{results}]}}"#,
        quote(&r.id),
        quote(&r.scope),
        quote(&r.basis),
        quote(&r.name),
        quote(&r.premise),
        quote(&r.limit),
        quote(&r.code),
        r.checks,
        string_list(&r.uses),
        string_list(&r.sources)
    )
}
fn digest(s: &str) -> String {
    sha256_hex(&sha256_bytes(s.as_bytes()))
}
fn references<'a>(blocks: &[Block<'a>]) -> Result<BTreeMap<&'a str, Vec<&'a str>>> {
    let mut pins = BTreeMap::new();
    for line in PINS.lines() {
        let (id, sum) = line.split_once('\t').ok_or("invalid binding")?;
        if pins.insert(id, sum).is_some() {
            return Err(format!("duplicate binding {id}"));
        }
    }
    // R08 escapes a literal comma in a cases row. The old display remains
    // pinned for the original edition and for historical replays.
    if blocks.iter().any(|b| b.kind == "inspect") {
        let corrected = include_str!("../../../../main/book/r08/bindings.tsv");
        for line in corrected.lines() {
            let (id, sum) = line.split_once('\t').ok_or("invalid revised binding")?;
            *pins.get_mut(id).ok_or("missing earlier binding")? = sum;
        }
    }
    let mut studies = BTreeMap::<_, Vec<_>>::new();
    for b in blocks.iter().filter(|b| b.kind == "study") {
        studies.entry(b.anchor).or_default().push(b.id);
    }
    let mut existing = BTreeMap::new();
    for b in blocks {
        if b.kind == "equation" {
            let links = b
                .labels
                .iter()
                .filter_map(|label| studies.get(label))
                .flatten()
                .copied()
                .collect::<Vec<_>>();
            if !links.is_empty() {
                existing.insert(b.id, links);
            }
        } else if b.kind != "style"
            || !matches!(b.id, "typst/preamble.typ" | "typst/lib/aod_schema.typ")
        {
            continue;
        }
        if pins.remove(b.id) != Some(digest(b.source).as_str()) {
            return Err(format!(
                "display changed or unbound at {}. Review the derivation before rebinding.",
                b.id
            ));
        }
    }
    if !pins.is_empty() {
        return Err(format!(
            "unresolved equation or macro binding {:?}",
            pins.keys().next()
        ));
    }
    Ok(existing)
}
pub(super) fn project(
    dir: &Path,
    blocks: &[Block<'_>],
    end: usize,
    facts: &Facts,
    receipts: &str,
    plans: &[String],
) -> Result<(String, usize, usize)> {
    let existing = references(blocks)?;
    let mut targets = BTreeMap::new();
    for line in include_str!("../../../../main/book/r07/targets.tsv")
        .lines()
        .skip(1)
    {
        let (id, tier) = line.split_once('\t').ok_or("invalid R06 inventory")?;
        if !matches!(tier, "given" | "local") || targets.insert(id, tier).is_some() {
            return Err("duplicate or invalid prior basis".into());
        }
    }
    let mut reach = BTreeMap::new();
    let mut review = String::from("equation\tprior\treach\tbasis\tchecks\tname\tlimit\n");
    let feeds = Inputs::new(dir, end, facts, receipts)?;
    let mut readings = BTreeMap::new();
    let mut totals = BTreeMap::<String, usize>::new();
    let filedir = dir.join("plans");
    fs::create_dir(&filedir).map_err(|e| e.to_string())?;
    let mut graph = String::from("source\tequation\n");
    for (i, &(name, default)) in SECTIONS.iter().enumerate() {
        let plan = if plans.is_empty() {
            default.to_owned()
        } else {
            crate::jitui::source(&plans[i], 524288)?
        };
        for r in execute(&feeds, name, &plan)? {
            if existing.contains_key(r.id.as_str()) || readings.contains_key(&r.id) {
                return Err(format!("repeated equation {}", r.id));
            }
            for prev in &r.uses {
                if !readings.contains_key(prev) {
                    return Err(format!("unbound prerequisite {prev}"));
                }
                writeln!(graph, "{prev}\t{}", r.id).unwrap();
            }
            let tier = if r.sources.iter().any(|key| !key.contains('.'))
                || r.uses
                    .iter()
                    .any(|parent| reach.get(parent) == Some(&"observed"))
            {
                "observed"
            } else if !r.sources.is_empty()
                || r.uses
                    .iter()
                    .any(|parent| reach.get(parent) == Some(&"given"))
            {
                "given"
            } else {
                "local"
            };
            reach.insert(r.id.clone(), tier);
            *totals.entry(r.basis.clone()).or_default() += 1;
            readings.insert(r.id.clone(), r);
        }
        save(&filedir, &format!("{name}.ao"), &plan)?;
    }
    let mut index =
        String::from("unit\tline\tequation\tkind\tbinding\tbasis\tchecks\tsources\tuses\tname\n");
    let mut log = String::from("equation\tstep\toperation\tvalue\n");
    let mut out = vec![];
    let mut checks = 0;
    for b in blocks.iter().filter(|b| b.kind == "equation") {
        write!(index, "{}\t{}\t{}\t", b.unit, b.line, b.id).unwrap();
        if let Some(keys) = existing.get(b.id) {
            writeln!(index, "study\t{}\t\t\t\t\t", keys.join(",")).unwrap();
        } else {
            let r = readings
                .remove(b.id)
                .ok_or_else(|| format!("no derivation for {}", b.id))?;
            writeln!(
                index,
                "derive\t{}\t{}\t{}\t{}\t{}\t{}",
                r.scope,
                r.basis,
                r.checks,
                join(&r.sources),
                join(&r.uses),
                r.name
            )
            .unwrap();
            r.append_steps(&mut log);
            checks += r.checks;
            let tier = reach[&r.id];
            let prior = targets.remove(r.id.as_str()).unwrap_or("");
            if !prior.is_empty() {
                writeln!(
                    review,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    r.id, prior, tier, r.basis, r.checks, r.name, r.limit
                )
                .unwrap();
            }
            out.push(json(&r, prior, tier));
        }
    }
    if !readings.is_empty() {
        return Err(format!("orphan derivation {:?}", readings.keys().next()));
    }
    let mut summary = format!(
        "studied\t{}\nderived\t{}\nchecks\t{}\n",
        existing.len(),
        out.len(),
        checks
    );
    for (k, count) in totals {
        writeln!(summary, "{k}\t{count}").unwrap();
    }
    if !targets.is_empty() {
        return Err("unresolved prior reading".into());
    }
    save(dir, "review.tsv", &review)?;
    save(dir, "coverage.tsv", &index)?;
    save(dir, "derivations.tsv", &log)?;
    save(dir, "dependencies.tsv", &graph)?;
    save(dir, "coverage-counts.tsv", &summary)?;
    Ok((format!("[{}]", out.join(",")), out.len(), checks))
}
