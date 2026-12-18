//! Parser for the Weave 05 edition. Source slices include their final LF.
//! Only an explicit native declaration supplies program bytes. In particular,
//! neither print literals nor the "read" metadata can launch a scene.
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;
const QUOTE: &str = "\"\"\"";
const UNITS: &[&str] = &[
    "Book",
    "Title",
    "Abstract",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "Resources",
];
// The publication profile is closed. Never resolve an arbitrary resource path.
const DRAWINGS: &[&str] = &[
    "all_scale_packet_kick_reflection",
    "closure_ladder",
    "curl_to_duon_current_support",
    "curling_curl_layers",
    "cycle_disturbance_shedding",
    "cycle_wave_identity",
    "duon_current_boundary_accounting",
    "field_dynamics_layered_main",
    "fractal_calculus_spine",
    "fractal_tesseract_q4_witness",
    "null_four_edge_x_witness",
    "sadar_b_scoped_afc_flux",
    "sadar_boundary_relative_balance",
    "scale_invariant_concentric_shells_r0_to_r3",
    "support_enclosure_retention",
];
fn resource(path: &str) -> Option<&'static str> {
    match path {
        "refs.bib" => Some("bibliography"),
        "typst/layout.typ" => Some("layout"),
        "typst/preamble.typ" | "typst/lib/aod_plots.typ" | "typst/lib/aod_schema.typ" => {
            Some("style")
        }
        _ => {
            let stem = path
                .strip_prefix("typst/lib/figures/main/")?
                .strip_suffix(".typ")?;
            DRAWINGS.contains(&stem).then_some("drawing")
        }
    }
}

#[derive(Debug)]
pub(super) struct Block<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub unit: &'a str,
    pub line: usize,
    pub anchor: &'a str,
    pub basis: &'a str,
    pub body: &'a str,
    pub source: &'a str,
    pub requires: Vec<&'a str>,
    pub labels: Vec<&'a str>,
}

fn ident(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes().all(|c| c.is_ascii_alphanumeric())
}
fn label(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b":._-".contains(&c))
}
fn angle(s: &str) -> Option<&str> {
    s.strip_prefix('<')?.strip_suffix('>').filter(|s| label(s))
}
fn labels(s: &str) -> Vec<&str> {
    s.split('<')
        .skip(1)
        .filter_map(|s| {
            s.split_once('>')
                .map(|(key, _)| key)
                .filter(|key| label(key))
        })
        .collect()
}

// Validate a single metadata string without interpreting it as another language.
fn quoted(s: &str) -> bool {
    let Some(content) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return false;
    };
    let mut chars = content.chars();
    let mut visible = false;
    while let Some(c) = chars.next() {
        match c {
            '"' | '\x00'..='\x1f' => return false,
            '\\' => match chars.next() {
                Some('"' | '\\' | '/' | 'b') => visible = true,
                Some('f' | 'r' | 'n' | 't') => (),
                Some('u') => {
                    let mut code = 0;
                    for _ in 0..4 {
                        let Some(d) = chars.next().and_then(|c| c.to_digit(16)) else {
                            return false;
                        };
                        code = code * 16 + d;
                    }
                    visible |= !char::from_u32(code).is_some_and(char::is_whitespace);
                }
                _ => return false,
            },
            _ => visible |= !c.is_whitespace(),
        }
    }
    visible
}

struct Input<'a> {
    rest: &'a str,
    line: usize,
}
impl<'a> Input<'a> {
    fn take(&mut self) -> Result<&'a str> {
        let (line, tail) = self
            .rest
            .split_once('\n')
            .ok_or("unexpected end of paper")?;
        self.line += 1;
        self.rest = tail;
        Ok(line)
    }
    fn until(&mut self, delimiter: &str) -> Result<&'a str> {
        let start = self.rest;
        loop {
            let size = start.len() - self.rest.len();
            let line = self.take()?;
            if line == delimiter {
                return if size > 0 {
                    Ok(&start[..size])
                } else {
                    Err("empty block".into())
                };
            }
            if line.trim() == QUOTE || (delimiter == "end" && line.trim_end().ends_with(QUOTE)) {
                return Err("misplaced quote delimiter".into());
            }
        }
    }
    fn meta(&mut self, key: &str) -> Result<()> {
        if !self.take()?.strip_prefix(key).is_some_and(quoted) {
            return Err(format!("expected nonempty quoted {key}"));
        }
        Ok(())
    }
    fn requires(&mut self) -> Result<Vec<&'a str>> {
        let names = self
            .take()?
            .strip_prefix("  from ")
            .ok_or("missing prerequisites")?;
        let mut seen = BTreeSet::new();
        names
            .split(", ")
            .map(|id| {
                if ident(id) && seen.insert(id) {
                    Ok(id)
                } else {
                    Err(format!("invalid or repeated prerequisite {id}"))
                }
            })
            .collect()
    }

    fn block(&mut self, unit: &'a str) -> Result<Block<'a>> {
        let start = self.rest;
        let (kind, args) = self
            .take()?
            .split_once(' ')
            .ok_or("expected a declaration")?;
        let mut b = Block {
            kind,
            id: "",
            unit,
            line: self.line,
            anchor: "",
            basis: "",
            body: "",
            source: "",
            requires: Vec::new(),
            labels: Vec::new(),
        };
        if unit == "Resources" {
            b.id = args
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix("\" \"\"\""))
                .filter(|p| resource(p) == Some(kind))
                .ok_or("invalid resource path or type")?;
            b.body = self.until(QUOTE)?;
        } else if kind == "inspect" && unit == "Book" && args == "manuscript \"\"\"" {
            b.id = "manuscript";
            b.body = self.until(QUOTE)?;
        } else if matches!(kind, "text" | "equation" | "figure" | "table") {
            let key = if matches!(kind, "figure" | "table") {
                self.meta("  name ")?;
                b.requires = self.requires()?;
                self.meta("  read ")?;
                if self.take()? != QUOTE {
                    return Err("expected visual literal".into());
                }
                args
            } else {
                args.strip_suffix(" \"\"\"").ok_or("expected literal")?
            };
            b.id = angle(key).ok_or("bad manuscript key")?;
            b.body = self.until(QUOTE)?;
            b.labels = labels(b.body);
            let agrees = match b.labels.first() {
                Some(&name) => b.id == name,
                None => b.id.starts_with(&format!("{kind}:{unit}:")),
            };
            if !agrees {
                return Err(format!("key {} disagrees with print literal", b.id));
            }
            if !display(kind, b.body) {
                return Err(format!("invalid {kind} display at {}", b.id));
            }
        } else {
            let (id, tail) = args
                .split_once(" at ")
                .filter(|(id, _)| ident(id))
                .ok_or("invalid declaration")?;
            b.id = id;
            let (target, mode) = tail.split_once(' ').unwrap_or((tail, ""));
            b.anchor = angle(target).ok_or("invalid anchor")?;
            let inner = self.rest;
            match kind {
                "native" => {
                    b.basis = mode
                        .strip_prefix("via ")
                        .filter(|m| {
                            matches!(
                                *m,
                                "prefix"
                                    | "prefix with localReturns"
                                    | "events"
                                    | "live"
                                    | "region"
                                    | "witness"
                                    | "kernel"
                            )
                        })
                        .ok_or("invalid native observer")?;
                    b.body = self.until("end")?;
                    if b.body.trim().is_empty()
                        || b.body
                            .lines()
                            .any(|s| s.starts_with("native ") || s.starts_with("study "))
                    {
                        return Err("invalid native block".into());
                    }
                }
                "study" => {
                    b.basis = mode
                        .strip_prefix("as ")
                        .filter(|m| matches!(*m, "model" | "identity" | "native" | "conditional"))
                        .ok_or("invalid study basis")?;
                    b.requires = self.requires()?;
                    self.meta("  name ")?;
                    self.meta("  premise ")?;
                    self.meta("  limit ")?;
                    // The exact evaluator owns statement types, domains and expressions.
                    let rows = self.until("end")?;
                    if !rows.lines().any(|s| s.starts_with("  calc "))
                        || !rows.lines().any(|s| s.starts_with("  check "))
                    {
                        return Err("study needs both calculations and checks".into());
                    }
                    b.body = &inner[..inner.len() - self.rest.len() - "end\n".len()];
                }
                "baseline" | "axiom" | "distinction" | "relation" | "motif" | "calculus"
                | "model" | "audit"
                    if tail == target =>
                {
                    if kind != "baseline" && (kind != "axiom" || self.rest.starts_with("  from ")) {
                        b.requires = self.requires()?;
                    }
                    self.meta("  name ")?;
                    self.meta("  definition ")?;
                    self.meta("  guard ")?;
                    b.body = &inner[..inner.len() - self.rest.len()];
                    if self.take()? != "end" {
                        return Err("expected end of concept".into());
                    }
                }
                _ => return Err("unknown declaration or qualifier".into()),
            }
        }
        b.source = &start[..start.len() - self.rest.len()];
        Ok(b)
    }
}

// Closed set of Main display forms. This does not evaluate Typst.
fn display(kind: &str, body: &str) -> bool {
    let mut lines = body.trim().lines().map(str::trim);
    let Some(first) = lines.next() else {
        return kind == "text";
    };
    let starts_display = |s: &str| {
        s.starts_with("$ ")
            || s.starts_with("#tagged-eq(")
            || s.starts_with("#math.equation(")
            || matches!(s, "#figure(" | "#aod-uncaptioned-longtable[#{")
    };
    if kind == "text" {
        return !starts_display(first) && !lines.any(starts_display);
    }
    if kind == "equation" {
        if first.starts_with("$ ") {
            let mut row = first;
            while !row
                .rsplit_once(" $ ")
                .is_some_and(|(_, s)| angle(s).is_some())
            {
                let Some(next) = lines.next() else {
                    return false;
                };
                if next.is_empty() || starts_display(next) {
                    return false;
                }
                row = next;
            }
            return lines.next().is_none();
        }
        return lines.next().is_none()
            && ((first.starts_with("#math.equation(block: true, numbering: none, $ ")
                && first.ends_with(" $)"))
                || (first.starts_with("#tagged-eq(\"")
                    && first.contains("\", $ ")
                    && first
                        .strip_suffix(')')
                        .and_then(|s| s.rsplit_once(" $, "))
                        .is_some_and(|(_, s)| angle(s).is_some())));
    }
    if first == "#aod-uncaptioned-longtable[#{" {
        return kind == "table" && lines.any(|s| s == "}]") && lines.next().is_none();
    }
    let (category, prefix) = if kind == "figure" {
        ("kind: image,", ") <fig:")
    } else {
        ("kind: table,", ") <tab:")
    };
    if first != "#figure(" || !lines.next().is_some_and(|s| s.starts_with(category)) {
        return false;
    }
    if kind == "figure" {
        let mut drawings = body
            .match_indices("#include \"../")
            .filter_map(|(offset, prefix)| {
                body[offset + prefix.len()..]
                    .split_once('"')
                    .map(|(name, _)| name)
            });
        if !drawings
            .next()
            .is_some_and(|path| resource(&format!("typst/{path}")) == Some("drawing"))
            || drawings.next().is_some()
        {
            return false;
        }
    }
    while let Some(s) = lines.next() {
        if s == "#figure(" {
            return false;
        }
        if s.starts_with(prefix) && angle(&s[2..]).is_some() {
            return lines.next().is_none();
        }
    }
    false
}

fn validate(blocks: &[Block<'_>]) -> Result<()> {
    let mut ids = BTreeSet::new();
    let mut labels = BTreeMap::new();
    let mut concepts = BTreeMap::new();
    let mut printed = BTreeSet::new();
    let mut resources = 0;
    for b in blocks {
        let space = if b.unit == "Resources" {
            resources += 1;
            "resource"
        } else if b.kind == "inspect" {
            "inspect"
        } else if b.anchor.is_empty() {
            printed.insert(b.unit);
            for &name in &b.labels {
                if labels.insert(name, b.unit).is_some() {
                    return Err(format!("duplicate print label {name}"));
                }
            }
            "literal"
        } else if matches!(b.kind, "native" | "study") {
            b.kind
        } else {
            concepts.insert(b.id, b);
            "concept"
        };
        if !ids.insert((space, b.id)) {
            return Err(format!("duplicate {space} {}", b.id));
        }
    }
    if printed.len() + 1 != UNITS.len() || resources != 5 + DRAWINGS.len() {
        return Err("incomplete print inputs".into());
    }
    for b in blocks {
        if !b.anchor.is_empty() && labels.get(b.anchor) != Some(&b.unit) {
            return Err(format!(
                "{} has missing or nonlocal anchor {}",
                b.id, b.anchor
            ));
        }
        for &dep in &b.requires {
            if !concepts.contains_key(dep) {
                return Err(format!("{} requires unknown concept {dep}", b.id));
            }
        }
    }
    // Resolve forward references without using publication order as a proof.
    let mut incoming = BTreeMap::new();
    let mut users = BTreeMap::<_, Vec<_>>::new();
    let mut ready = Vec::new();
    for (&id, b) in &concepts {
        if b.requires.is_empty() {
            ready.push(id);
        }
        incoming.insert(id, b.requires.len());
        for &dep in &b.requires {
            users.entry(dep).or_default().push(id);
        }
    }
    while let Some(id) = ready.pop() {
        for child in users.get(id).into_iter().flatten() {
            let n = incoming.get_mut(child).unwrap();
            *n -= 1;
            if *n == 0 {
                ready.push(child);
            }
        }
    }
    if let Some((id, _)) = incoming.iter().find(|(_, n)| **n != 0) {
        return Err(format!("cyclic prerequisite chain at {id}"));
    }
    Ok(())
}

pub(super) fn parse(paper: &str) -> Result<Vec<Block<'_>>> {
    if !paper.ends_with('\n') || paper.contains(['\r', '\0']) {
        return Err("expected LF-terminated a|Ω source".into());
    }
    let mut input = Input {
        rest: paper,
        line: 0,
    };
    if input.take()? != "paper AOD in a|Ω" {
        return Err("missing AOD paper signature".into());
    }
    let mut order = UNITS.iter();
    let mut unit = None;
    let mut blocks = Vec::new();
    loop {
        if input.rest.starts_with('\n') {
            input.take()?;
            continue;
        }
        if input.rest.starts_with("unit ") {
            let name = &input.take()?[5..];
            if order.next() != Some(&name) {
                return Err(format!("unexpected unit {name}"));
            }
            unit = Some(name);
        } else if input.rest.starts_with("end paper\n") {
            input.take()?;
            if !input.rest.is_empty() || order.next().is_some() {
                return Err("incomplete units or trailing data".into());
            }
            break;
        } else {
            blocks.push(
                input
                    .block(unit.ok_or("missing unit")?)
                    .map_err(|e| format!("line {}: {e}", input.line))?,
            );
        }
    }
    validate(&blocks)?;
    Ok(blocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAPER: &str = include_str!("../../../../AOD.ao");

    #[test]
    fn publication_spans_and_dependencies() {
        let blocks = parse(PAPER).unwrap();
        assert_eq!(blocks.len(), 989);
        assert_eq!(blocks.iter().map(|b| b.labels.len()).sum::<usize>(), 479);
        assert_eq!(blocks.iter().filter(|b| b.kind == "native").count(), 8);
        assert_eq!(blocks.iter().filter(|b| b.kind == "study").count(), 91);
        let concepts = blocks
            .iter()
            .filter(|b| !b.anchor.is_empty() && b.basis.is_empty());
        assert_eq!(concepts.clone().count(), 104);
        assert_eq!(concepts.map(|b| b.requires.len()).sum::<usize>(), 141);
        let lines: Vec<_> = PAPER.lines().collect();
        for b in blocks {
            assert_eq!(b.source.lines().next(), Some(lines[b.line - 1]));
            assert!(b.source.contains(b.body));
        }
    }

    #[test]
    fn reject_misplaced_reads_and_bad_dependencies() {
        for (before, after) in [
            ("unit Abstract", "unit Title"),
            ("\"refs.bib\"", "\"../refs.bib\""),
            ("equation <eq:null-axiom>", "text <eq:null-axiom>"),
            ("table <tab:cc-families>", "figure <tab:cc-families>"),
            ("via prefix with localReturns", "via live with localReturns"),
            ("end paper\n", "end paper\nunit A\n"),
            ("native recurrence at", "native distinction at"),
            (
                "study hingeAndDwell at <eq:hinge-grammar>",
                "study hingeAndDwell at <eq:beat-reclosure>",
            ),
            ("  from nullSameness\n", "  from nowhere\n"),
            ("  from nullSameness\n", "  from hinge\n"),
            (
                "  from nullSameness\n",
                "  from nullSameness, nullSameness\n",
            ),
            ("  name \"Null sameness\"", "  name \"bad\\q\""),
            ("  name \"Null sameness\"", "  name \"one\" \"two\""),
            ("  name \"Null sameness\"", "  name \"\\u0020\""),
        ] {
            assert!(PAPER.contains(before));
            assert!(
                parse(&PAPER.replacen(before, after, 1)).is_err(),
                "accepted {after}"
            );
        }
    }

    #[test]
    fn declarations_in_print_literals_stay_inert() {
        fn programs(p: &str) -> Vec<(&str, &str)> {
            parse(p)
                .unwrap()
                .into_iter()
                .filter(|b| b.kind == "native")
                .map(|b| (b.id, b.body))
                .collect()
        }
        let edited = PAPER.replacen(
            "AFC begins with Null sameness.",
            "AFC begins with Null sameness.\nnative pretend at <eq:inert> via live\nend",
            1,
        );
        assert_ne!(PAPER, edited);
        assert_eq!(programs(PAPER), programs(&edited));
    }
}
