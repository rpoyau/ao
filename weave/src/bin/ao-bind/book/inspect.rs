//! Bind a paper's *own* declarations as ordinary read-only relations.
//! This adapter exposes syntax. All joins, cuts and checks are authored in the paper.
use super::{derivations, save, Block, Facts, Result};
use crate::reading::derive::{execute, Inputs};
use std::path::Path;

pub(super) fn read(dir: &Path, blocks: &[Block<'_>]) -> Result<String> {
    let Some(inspect) = blocks.iter().find(|b| b.kind == "inspect") else {
        return Ok(String::new());
    };
    let empty = Facts::new();
    let mut input = Inputs::document(&empty);
    let mut terms = vec![];
    let mut links = vec![];
    let mut figures = vec![];
    let mut drawings = vec![];
    let mut motives = vec![];
    for b in blocks {
        match b.kind {
            "drawing" => drawings.push(vec![b.id.to_owned(), b.line.to_string()]),
            "figure" => {
                let drawing = b
                    .body
                    .split_once("#include \"../")
                    .and_then(|(_, s)| s.split_once('"'))
                    .ok_or("missing figure path")?
                    .0;
                figures.push(vec![
                    b.id.to_owned(),
                    format!("typst/{drawing}"),
                    b.unit.to_owned(),
                    b.line.to_string(),
                ]);
            }
            _ if !b.anchor.is_empty() && b.basis.is_empty() => {
                terms.push(vec![b.id.to_owned(), b.kind.to_owned(), b.line.to_string()]);
                for &key in &b.requires {
                    links.push(vec![key.to_owned(), b.id.to_owned()]);
                }
                if b.kind == "motif" {
                    motives.push(vec![b.id.to_owned(), b.line.to_string()]);
                }
            }
            _ => {}
        }
    }
    input.ledger("terms", &["term", "stage"], &["position"], terms)?;
    input.ledger("prerequisites", &["parent", "child"], &[], links)?;
    input.ledger("motifs", &["term"], &["position"], motives)?;
    input.ledger(
        "pictures",
        &["figure", "drawing", "unit"],
        &["position"],
        figures,
    )?;
    input.ledger("artwork", &["drawing"], &["location"], drawings)?;
    let mut log = String::from("reading\tstep\texpression\tresult\n");
    let results = execute(&input, "manuscript", inspect.body)?;
    for r in &results {
        r.append_steps(&mut log);
    }
    save(dir, "manuscript.tsv", &log)?;
    save(dir, "manuscript.ao", inspect.body)?;
    let entries = results
        .iter()
        .map(|r| derivations::json(r, "", "observed"))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("\"inspections\":[{entries}],"))
}
