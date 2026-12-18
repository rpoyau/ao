//! Bind a Weave manuscript to the native observers. The manuscript drives
//! every carrier input. A read, a chart or a check cannot supply one.
mod derivations;
mod edition;
mod inspect;
mod parse;
use super::{
    jitui::{self, quote},
    reading, scene,
};
use parse::Block;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::Path,
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, String>;
type Facts = BTreeMap<String, i128>;
const SEC4: &str = include_str!("../../../../main/book/r01/section4.ao");
const VIEW: &str = include_str!("../../../../main/book/r04/atlas.ao");
const PORT: &str = include_str!("../../../../main/book/r04/port.ao");
const EMISSIONS: &str = include_str!("../../../../main/book/r04/emissions.ao");
const RETURNS: &str = include_str!("../../../../main/book/r05/returns.ao");
const MEASURES: &str = include_str!("../../../../main/book/r05/measures.ao");
const TEMPLATE: &str = include_str!("../../../../main/book/r07/reader.html");

fn save(dir: &Path, name: &str, body: &str) -> Result<()> {
    fs::write(dir.join(name), body).map_err(|e| format!("{name}: {e}"))
}
fn load(dir: &Path, name: &str) -> Result<String> {
    fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"))
}
// Existing native entry points that write streams run in their own process.
// No shell or author-supplied command, argument, output name or output path.
fn observe(dir: &Path, op: &str, input: &str, output: &str, rest: &[&str]) -> Result<()> {
    let path = dir.join(output);
    let file = fs::File::create(&path).map_err(|e| e.to_string())?;
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let receipt = Command::new(exe)
        .arg(op)
        .arg(dir.join(input))
        .args(rest)
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if !receipt.status.success() {
        return Err(format!(
            "{input} ({op}): {}",
            String::from_utf8_lossy(&receipt.stderr)
        ));
    }
    if !(1..=64 * 1024 * 1024).contains(&fs::metadata(path).map_err(|e| e.to_string())?.len()) {
        return Err(format!("empty or oversized {output}"));
    }
    Ok(())
}

fn array(x: &[&str]) -> String {
    format!(
        "[{}]",
        x.iter().map(|s| quote(s)).collect::<Vec<_>>().join(",")
    )
}
fn object<'a>(items: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let parts = items
        .into_iter()
        .map(|(k, v)| format!("{}:{}", quote(k), quote(v)))
        .collect::<Vec<_>>();
    format!("{{{}}}", parts.join(","))
}
fn index(b: &Block<'_>) -> String {
    format!(
        r#"{{"kind":{},"id":{},"unit":{},"line":{},"last":{},"anchor":{},"basis":{},"labels":{},"requires":{}}}"#,
        quote(b.kind),
        quote(b.id),
        quote(b.unit),
        b.line,
        b.line + b.source.lines().count() - 1,
        quote(b.anchor),
        quote(b.basis),
        array(&b.labels),
        array(&b.requires)
    )
}

fn collect(
    dir: &Path,
    paper: &str,
    blocks: &[Block<'_>],
    plan_paths: &[String],
) -> Result<(String, String)> {
    let mut transition = None;
    let mut motion = None;
    let mut names = BTreeSet::new();
    for b in blocks.iter().filter(|b| b.kind == "native") {
        let op = match (b.id, b.basis) {
            ("distinction" | "overlap", "prefix") | ("recurrence", "prefix with localReturns") => {
                "jitcli"
            }
            ("folds", "events") => "events",
            ("contact", "witness") => "witness",
            ("tower", "live") => "live",
            ("motion", "region") => "run",
            ("transition", "kernel") => "prefixes",
            _ => return Err(format!("unsupported native binding at line {}", b.line)),
        };
        if !names.insert(b.id) {
            return Err("duplicate scene".into());
        }
        let file = format!("{}.ao", b.id);
        save(dir, &file, b.body)?;
        if op == "prefixes" || op == "run" {
            let (log, end) = scene::committed(b.body)?;
            if op == "prefixes" {
                save(dir, "transition.tsv", &log)?;
                transition = Some((log, end));
                continue;
            }
            save(dir, "motion.prefixes.tsv", &log)?;
            motion = Some((b.body, log, end));
        }
        observe(dir, op, &file, &format!("{}.tsv", b.id), &[])?;
        if b.basis == "prefix with localReturns" {
            observe(dir, "local-returns", &file, "localReturns.tsv", &[])?;
        }
    }
    if names.len() != 8 {
        return Err("incomplete Weave native profile".into());
    }
    let (log, end) = transition.ok_or("missing kernel")?;
    let (evidence, mut chart) = reading::chart_log(paper, SEC4, VIEW, &log, end)?;
    save(dir, "transition.read.tsv", &evidence)?;
    let mut kernel = Facts::new();
    for line in evidence.lines().filter(|s| s.starts_with("fact\t")) {
        let mut it = line.split('\t').skip(1);
        let name = it.next().ok_or("fact name")?;
        let value = it
            .next()
            .ok_or("fact scalar")?
            .parse::<i128>()
            .map_err(|e| e.to_string())?;
        if it.next().is_some() || kernel.insert(name.to_owned(), value).is_some() {
            return Err("invalid kernel receipt".into());
        }
    }
    let measures = reading::measures05::facts(dir)?;
    let (body, occurrences, cut) = motion.ok_or("missing region")?;
    let transport = reading::transport::read(body, &occurrences, cut, &measures)?;
    save(dir, "transport.read.tsv", &transport)?;
    let returns = reading::returns05::facts(dir)?;
    let mut facts = Facts::new();
    let mut origins = BTreeMap::new();
    for (name, map) in [
        ("returns", returns),
        ("measures", measures),
        ("transition", kernel),
    ] {
        for (k, v) in map {
            origins.insert(k.clone(), name);
            if facts.insert(k.clone(), v).is_some() {
                return Err(format!("multiple owners for @{k}"));
            }
        }
    }
    let mut receipts = String::new();
    for b in blocks.iter().filter(|b| b.kind == "study") {
        let result = reading::studies::evaluate(b.source, &facts)
            .map_err(|e| format!("line {} ({}): {e}", b.line, b.id))?;
        receipts.push_str(&result);
    }
    save(dir, "studies.tsv", &receipts)?;
    let rows = facts
        .iter()
        .map(|(k, v)| format!("{k}\t{v}\t{}\n", origins[k]))
        .collect::<String>();
    save(dir, "facts.tsv", &rows)?;

    // This port is a separate sensor for the R04 chart. Its receipts never
    // enter the paper fact map or any of the paper's study calculations.
    save(dir, "port.ao", PORT)?;
    observe(dir, "delivery", "port.ao", "port.tsv", &["seeds", "3", "6"])?;
    chart.push_str(&reading::delivered::render(
        &load(dir, "port.tsv")?,
        EMISSIONS,
    )?);
    let atlas = jitui::offline(&evidence, &chart)?;
    let plans = object([
        ("transition", SEC4),
        ("measures", MEASURES),
        ("returns", RETURNS),
        ("transport", reading::transport::PLAN),
    ]);
    let reads = object([
        ("transition", evidence.as_str()),
        ("measures", load(dir, "measures.read.tsv")?.as_str()),
        ("returns", load(dir, "returns.read.tsv")?.as_str()),
        ("transport", transport.as_str()),
    ]);
    let (derivations, n, checks) =
        derivations::project(dir, blocks, end, &facts, &receipts, plan_paths)?;
    let values = facts
        .iter()
        .map(|(k, v)| format!("{}:{}", quote(k), quote(&v.to_string())))
        .collect::<Vec<_>>()
        .join(",");
    let owners = object(origins.iter().map(|(k, v)| (k.as_str(), *v)));
    let self_reads = inspect::read(dir, blocks)?;
    let json = format!(
        r#"{{{self_reads}"derivations":{derivations},"source":{},"blocks":[{}],"receipts":{},"facts":{{{values}}},"origins":{owners},"plans":{plans},"reads":{reads},"atlas":{}}}"#,
        quote(paper),
        blocks.iter().map(index).collect::<Vec<_>>().join(","),
        quote(&receipts),
        quote(&atlas)
    );
    let summary = format!(
        "{} blocks, {} native declarations, {} facts, {} studies, {} calculations, {} study checks, {n} derivations, {checks} derivation checks",
        blocks.len(),
        names.len(),
        facts.len(),
        blocks.iter().filter(|b| b.kind == "study").count(),
        receipts.lines().filter(|l| l.starts_with("calc\t")).count(),
        receipts
            .lines()
            .filter(|l| l.starts_with("check\t"))
            .count()
    );
    Ok((json, summary))
}

fn directory(dir: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .map_err(|e| format!("need a fresh output directory: {e}"))
}

fn page(json: &str) -> Result<String> {
    let (before, after) = TEMPLATE
        .split_once("__AO_BOOK__")
        .ok_or("missing book slot")?;
    Ok(format!("{before}{json}{after}"))
}

// Rebuild into an isolated scratch directory. An invalid change cannot
// replace the last good page. No request bytes can become source bytes.
fn live(file: &str, plans: &[String]) -> Result<(String, String)> {
    use ao_target_x86_64::{sha256_bytes, sha256_hex};
    let paper = jitui::source(file, 4 * 1024 * 1024)?;
    let blocks = parse::parse(&paper)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let scratch = env::temp_dir().join(format!("ao-main-{}-{nonce}", std::process::id()));
    directory(&scratch)?;
    let result = collect(&scratch, &paper, &blocks, plans);
    fs::remove_dir_all(&scratch).map_err(|e| e.to_string())?;
    let (json, _) = result?;
    let rev = sha256_hex(&sha256_bytes(json.as_bytes()));
    let live_json = format!(
        r#"{{"live":true,"rev":{},{}"#,
        quote(&rev),
        json.strip_prefix('{').ok_or("invalid book")?
    );
    let html = page(&live_json)?.replacen(
        "default-src 'none';",
        "default-src 'none'; connect-src 'self';",
        1,
    );
    Ok((rev, html))
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    let (command, folder) =
        match args {
            [a, b, option, folder] if option == "--derive" => ((a, b), Some(folder.as_str())),
            [a, b] => ((a, b), None),
            _ => return Err(
                "usage: ao book (AOD.ao NEW_DIRECTORY | serve AOD.ao) [--derive PLAN_DIRECTORY]"
                    .into(),
            ),
        };
    let (file, target) = command;
    let plans = derivations::paths(folder)?;
    if file == "serve" {
        let mut watch = vec![target.as_str()];
        watch.extend(plans.iter().map(String::as_str));
        return jitui::watch_book(&watch, || live(target, &plans));
    }
    let paper = jitui::source(file, 4 * 1024 * 1024)?;
    let blocks = parse::parse(&paper)?;
    let dir = Path::new(target);
    directory(dir)?;
    let (json, summary) = collect(dir, &paper, &blocks, &plans)?;
    edition::emit(dir, &blocks)?;
    save(dir, "book.json", &json)?;
    save(dir, "Main.html", &page(&json)?)?;
    println!("{summary}");
    Ok(())
}
