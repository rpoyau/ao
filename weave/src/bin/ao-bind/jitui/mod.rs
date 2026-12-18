//! One verified graph, with offline and loopback display surfaces.
mod server;

use super::{reading, retention};
use std::{
    fmt::Write,
    fs::File,
    io::{self, Read, Write as _},
};
type Result<T> = std::result::Result<T, String>;
const USAGE: &str = "ao jitui (serve|export|data) VIEW [--receipts LEDGER OBSERVER] (PAPER PLAN | --state FILE OWNER:SCOPE)";
struct Page {
    rev: String,
    html: String,
    data: String,
}

fn fingerprint(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, v| {
        (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
    })
}

pub(crate) fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' | '\0'..='\u{1f}' => {
                write!(out, "\\u{:04x}", c as u32).unwrap()
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn read(path: &str, cap: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let file = File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("expected a regular file".into());
    }
    file.take(cap as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > cap {
        return Err("input size limit".into());
    }
    Ok(data)
}
pub(crate) fn source(path: &str, cap: usize) -> Result<String> {
    String::from_utf8(read(path, cap)?).map_err(|_| "invalid source encoding".into())
}
fn split_ports(args: &[String]) -> (Option<(&str, &str)>, &[String]) {
    match args {
        [flag, ledger, plan, rest @ ..] if flag == "--receipts" => (Some((ledger, plan)), rest),
        _ => (None, args),
    }
}
// Cache only one verified base. Compare exact input bytes, never revision
// fingerprints. An independent delivery update cannot rerun the scene.
#[derive(PartialEq)]
enum Input {
    State(Vec<u8>, String),
    Paper(String, String),
}
struct Base {
    view: String,
    input: Input,
    layer: String,
    frames: String,
    revision: u64,
}
fn build(layout: &str, args: &[String], live: bool, cache: &mut Option<Base>) -> Result<Page> {
    let view = source(layout, 65536)?;
    let (ports, body) = split_ports(args);
    let input = match body {
        [option, path, id] if option == "--state" => {
            Input::State(read(path, 1_200_000)?, id.clone())
        }
        [paper, plan] => Input::Paper(source(paper, 4 * 1024 * 1024)?, source(plan, 65536)?),
        _ => return Err(USAGE.into()),
    };
    if !cache
        .as_ref()
        .is_some_and(|b| b.view == view && b.input == input)
    {
        let (receipt, layer, owner, scope, revision) = match &input {
            Input::State(data, id) => retention::charted(data, id, &view)?,
            Input::Paper(paper, plan) => {
                let (receipt, layer) = reading::charted(paper, plan, &view)?;
                let revision = fingerprint(&receipt);
                (receipt, layer, 0, 0, revision)
            }
        };
        let frames = retention::frames::render(&receipt, owner, scope, revision)?;
        *cache = Some(Base {
            view,
            input,
            layer,
            frames,
            revision,
        });
    }
    let base = cache.as_ref().ok_or("missing verified view")?;
    let revision = base.revision;
    let mut layer = base.layer.clone();
    if let Some((ledger, observer)) = ports {
        if !layer.lines().any(|s| s.starts_with("motion\t")) {
            return Err("receipt overlay requires moving atlas".into());
        }
        // Separate, read-only sensor. Nothing here can change a §4 row.
        layer.push_str(&reading::delivered::render(
            &source(ledger, 1_048_576)?,
            &source(observer, 65536)?,
        )?);
    }
    Ok(page(revision, &base.frames, &layer, live))
}

/// Reuse an evaluated manuscript scope without executing its carrier again.
pub(crate) fn offline(receipt: &str, layer: &str) -> Result<String> {
    let rev = fingerprint(receipt);
    let frames = retention::frames::render(receipt, 0, 0, rev)?;
    Ok(page(rev, &frames, layer, false).html)
}

fn page(revision: u64, frames: &str, layer: &str, live: bool) -> Page {
    let rev = format!("{revision:016x}-{:016x}", fingerprint(&layer));
    let data = format!(
        "{{\"rev\":\"{rev}\",\"live\":{live},\"feed\":{},\"atlas\":{}}}",
        quote(frames),
        quote(layer)
    );
    let html = include_str!("surface.html").replacen("__AO_STATE__", &data, 1);
    Page { rev, data, html }
}

/// One read-only local watch. A source save is the sole rebuild trigger.
pub(crate) fn watch_book(
    files: &[&str],
    mut build: impl FnMut() -> Result<(String, String)>,
) -> Result<()> {
    server::serve(0, files, || {
        let (rev, html) = build()?;
        let data = format!(r#"{{"rev":{}}}"#, quote(&rev));
        Ok(Page { rev, html, data })
    })
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let [mode, layout, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let mut paths = vec![layout.as_str()];
    let (ports, body) = split_ports(rest);
    if let Some((ledger, observer)) = ports {
        paths.extend([ledger, observer]);
    }
    match body {
        [option, path, _] if option == "--state" => paths.push(path),
        [paper, plan] => paths.extend([paper.as_str(), plan.as_str()]),
        _ => return Err(USAGE.into()),
    }
    let mut cache = None;
    match mode.as_str() {
        "serve" => server::serve(0, &paths, || build(layout, rest, true, &mut cache)),
        "data" | "export" => {
            let page = build(layout, rest, false, &mut cache)?;
            let value = if mode == "export" {
                page.html
            } else {
                page.data
            };
            io::stdout()
                .lock()
                .write_all(value.as_bytes())
                .map_err(|e| e.to_string())
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAPER: &str = include_str!("../../../../AOD.ao");
    const PLAN: &str = include_str!("../../../../main/book/r01/section4.ao");
    const VIEW: &str = include_str!("../../../../main/book/r03/atlas.ao");
    #[test]
    fn atlas_is_passive_and_recovered_coordinates_agree() {
        let expected = reading::run(PAPER, PLAN).unwrap();
        let (receipt, atlas) = reading::charted(PAPER, PLAN, VIEW).unwrap();
        assert_eq!(receipt, expected);
        let fields = reading::retained::capture(PAPER, PLAN).unwrap();
        let (restored, chart) = reading::retained::restore(&fields, Some(VIEW)).unwrap();
        assert_eq!(
            (restored.as_str(), chart.as_str()),
            (expected.as_str(), atlas.as_str())
        );
        assert!(atlas.contains("balance\t4\t0011\t18\t2\t2\t2\t16\t0\n"));
        let mirror = VIEW.replace("calc x = r *", "calc x = (0 - r) *");
        let (same, other) = reading::charted(PAPER, PLAN, &mirror).unwrap();
        assert_eq!(same, receipt);
        assert_ne!(atlas, other);
        assert_eq!(
            atlas
                .lines()
                .filter(|s| s.starts_with("balance\t"))
                .collect::<Vec<_>>(),
            other
                .lines()
                .filter(|s| s.starts_with("balance\t"))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn no_partial_chart_or_unbound_projection() {
        for bad in [
            VIEW.replace("path after radix", "path before radix"),
            VIEW.replace("forward == 1", "forward == 0"),
            VIEW.replace("radix 24", "radix 2"),
            VIEW.replace("observe points vertex x y", "observe points vertex y x"),
            VIEW.replace("inside == 1", "inside == 0"),
            VIEW.replace("observe marks id cx cy scale tx ty paths", ""),
            VIEW.replace("observe regions region vertex", "study conditionHOne"),
        ] {
            assert!(reading::charted(PAPER, PLAN, &bad).is_err());
        }
        assert!(reading::charted(
            PAPER,
            &PLAN.replace("observe forms", "// observe forms"),
            VIEW
        )
        .is_err());
    }
    #[test]
    fn data_cannot_terminate_the_embedded_json() {
        let encoded = quote("</script>\u{2028}\n\"\\");
        assert!(!encoded.contains('<'));
        assert!(encoded.contains("\\u003c/script\\u003e\\u2028\\n\\\"\\\\"));
    }
}
