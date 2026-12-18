//! Reconstruct inert print sources without invoking a typesetter. Unit paths
//! are edition bindings. A string in the paper cannot pick an output path.
use super::{parse::Block, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
};

fn path(unit: &str) -> Result<&'static str> {
    Ok(match unit {
        "Book" => "typst/main.typ",
        "Title" => "typst/sections/00_title.typ",
        "Abstract" => "typst/sections/01_abstract.typ",
        "1" => "typst/sections/03_afc_basis.typ",
        "2" => "typst/sections/04_cut_running_fractal_tesseract.typ",
        "3" => "typst/sections/05_curl_closure_duon_current.typ",
        "4" => "typst/sections/06_wave_state_relational_time.typ",
        "5" => "typst/sections/06_field.typ",
        "6" => "typst/sections/08_awareness_learning_mindfulness.typ",
        "7" => "typst/sections/07_cell_measures_mappings.typ",
        "A" => "typst/appendices/A_fractal_address_bip_biz.typ",
        "B" => "typst/appendices/B_curling_curls.typ",
        "C" => "typst/appendices/C_stochastic_crowning.typ",
        "D" => "typst/appendices/D_cycle_shedding_demonstration.typ",
        "E" => "typst/appendices/E_glossary.typ",
        "F" => "typst/appendices/F_wave.typ",
        "G" => "typst/appendices/G_symbolic_cancellation_check.typ",
        "H" => "typst/appendices/H_combinatorics_rd_tests.typ",
        "I" => "typst/appendices/I_path_complexity_prototype_quarantine.typ",
        "J" => "typst/appendices/J_ao_field_fractal_properties.typ",
        _ => return Err("unknown print unit".into()),
    })
}
pub(super) fn emit(dir: &Path, blocks: &[Block<'_>]) -> Result<()> {
    let mut files = BTreeMap::<&str, String>::new();
    let mut equations = String::from("unit\tline\tequation\tstudies\n");
    let mut deps = String::from("prerequisite\tconcept\tstage\tunit\tanchor\n");
    let mut studies = BTreeMap::<&str, BTreeSet<&str>>::new();
    for b in blocks {
        if b.kind == "study" {
            studies.entry(b.anchor).or_default().insert(b.id);
        } else if !b.anchor.is_empty() && b.basis.is_empty() {
            for earlier in &b.requires {
                writeln!(
                    deps,
                    "{earlier}\t{}\t{}\t{}\t{}",
                    b.id, b.kind, b.unit, b.anchor
                )
                .unwrap();
            }
        }
    }
    for b in blocks {
        if b.kind == "equation" {
            let linked = b
                .labels
                .iter()
                .filter_map(|label| studies.get(label))
                .flatten()
                .copied()
                .collect::<Vec<_>>();
            writeln!(
                equations,
                "{}\t{}\t{}\t{}",
                b.unit,
                b.line,
                b.id,
                linked.join(",")
            )
            .unwrap();
        }
        let location = match b.kind {
            "text" | "equation" | "table" | "figure" => path(b.unit)?,
            // parse::resource validates each exact path against a closed list.
            "drawing" | "layout" | "bibliography" | "style" => b.id,
            _ => continue,
        };
        files.entry(location).or_default().push_str(b.body);
    }
    for (file, contents) in files {
        let output = dir.join("print").join(file);
        fs::create_dir_all(output.parent().ok_or("print directory")?).map_err(|e| e.to_string())?;
        fs::write(output, contents).map_err(|e| e.to_string())?;
    }
    super::save(dir, "equations.tsv", &equations)?;
    super::save(dir, "concepts.tsv", &deps)
}
