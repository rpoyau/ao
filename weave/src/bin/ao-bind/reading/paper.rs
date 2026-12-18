//! Select native scenes and consume the paper's own scalar studies.
//! Literal bodies are inert. No scene or study is selected by its contents.
use super::expr::{self, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
type Result<T> = std::result::Result<T, String>;

fn ident(s: &str) -> bool {
    s.len() <= 64
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

struct Block<'a> {
    line: usize,
    anchor: &'a str,
    basis: &'a str,
    body: Vec<&'a str>,
}

fn block<'a>(paper: &'a str, kind: &str, name: &str) -> Result<Block<'a>> {
    if !ident(name) {
        return Err(format!("invalid {kind} name"));
    }
    let mut found = None;
    let mut lines = paper.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        if line.trim_end().ends_with("\"\"\"") {
            if !lines.by_ref().any(|(_, s)| s.trim() == "\"\"\"") {
                return Err(format!("unclosed literal at line {}", i + 1));
            }
            continue;
        }
        let mut words = line.split_ascii_whitespace();
        if words.next() != Some(kind) || words.next() != Some(name) {
            continue;
        }
        let line_no = i + 1;
        let invalid = || format!("invalid or repeated {kind} {name} at line {line_no}");
        let header = line.split(' ').collect::<Vec<_>>();
        let [head, key, "at", anchor, qualifier, basis] = header.as_slice() else {
            return Err(invalid());
        };
        let anchor = anchor
            .strip_prefix('<')
            .and_then(|a| a.strip_suffix('>'))
            .ok_or_else(invalid)?;
        if *head != kind
            || *key != name
            || found.is_some()
            || !anchor
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
            || !anchor
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b":._-".contains(&b))
            || !matches!(
                (kind, *qualifier, *basis),
                ("native", "via", "kernel") | ("study", "as", "native" | "conditional")
            )
        {
            return Err(invalid());
        }
        let mut body = Vec::new();
        loop {
            let (_, row) = lines.next().ok_or_else(invalid)?;
            if row == "end" {
                break;
            }
            if row.starts_with("study ")
                || row.starts_with("native ")
                || row.trim_end().ends_with("\"\"\"")
            {
                return Err(invalid());
            }
            body.push(row);
        }
        if body.is_empty() {
            return Err(invalid());
        }
        found = Some(Block {
            line: line_no,
            anchor,
            basis,
            body,
        });
    }
    found.ok_or_else(|| format!("missing {kind} {name}"))
}

// Keep only the selected source declaration. The location distinguishes
// the paper's own span from an arbitrarily reordered excerpt.
pub(super) fn study_source(paper: &str, name: &str) -> Result<(usize, String)> {
    let b = block(paper, "study", name)?;
    let mut code = paper
        .lines()
        .skip(b.line - 1)
        .take(b.body.len() + 2)
        .collect::<Vec<_>>()
        .join("\n");
    code.push('\n');
    Ok((b.line, code))
}

pub(super) fn scene(paper: &str, name: &str) -> Result<String> {
    Ok(block(paper, "native", name)?.body.join("\n") + "\n")
}

pub(super) fn study(paper: &str, name: &str, facts: &BTreeMap<String, Value>) -> Result<String> {
    let b = block(paper, "study", name)?;
    let mut out = format!("study\t{name}\t{}\t{}\t{}\n", b.basis, b.anchor, b.line);
    let mut vars = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (offset, row) in b.body.iter().enumerate() {
        let error = |why: &str| format!("{name} line {}: {why} in {row}", b.line + offset + 1);
        let (op, text) = row
            .strip_prefix("  ")
            .and_then(|s| s.split_once(' '))
            .filter(|(_, s)| !s.is_empty() && !s.contains('\t'))
            .ok_or_else(|| error("bad statement"))?;
        match op {
            "name" | "premise" | "limit"
                if !seen.contains(op)
                    && text.len() > 2
                    && text.starts_with('"')
                    && text.ends_with('"') =>
            {
                ()
            }
            "from" if !seen.contains(op) && text.split(", ").all(ident) => (),
            "given" | "calc" if !seen.contains("check") => {
                let (key, source) = text
                    .split_once(" = ")
                    .filter(|(k, _)| ident(k) && !vars.contains_key(*k))
                    .ok_or_else(|| error("invalid or repeated binding"))?;
                let value = if op == "given" {
                    let fact = source
                        .strip_prefix('@')
                        .filter(|s| ident(s) && !seen.contains("calc"))
                        .ok_or_else(|| error("expected initial @binding"))?;
                    let value = facts.get(fact).ok_or_else(|| error("missing fact"))?;
                    value.as_int().map_err(|e| error(&e))?;
                    writeln!(out, "binding\t{name}.{key}\tInteger\t@{fact}").unwrap();
                    value.clone()
                } else {
                    let value = expr::eval(source, &vars).map_err(|e| error(&e))?;
                    writeln!(out, "binding\t{name}.{key}\tNumber\t{source}").unwrap();
                    writeln!(out, "calc\t{name}\t{key}\t{value}\t{source}").unwrap();
                    value
                };
                vars.insert(key.to_owned(), value);
            }
            "check" if seen.contains("calc") => {
                if !expr::check(text, &vars).map_err(|e| error(&e))? {
                    return Err(error("failed check"));
                }
                writeln!(out, "check\t{name}\tpass\t{text}").unwrap();
            }
            _ => return Err(error("unsupported or out-of-order statement")),
        }
        seen.insert(op);
    }
    for key in ["name", "from", "premise", "limit", "given", "calc", "check"] {
        if !seen.contains(key) {
            return Err(format!("{name} line {}: missing {key}", b.line));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_is_inert_and_scene_is_unique() {
        let src = "text <t> \"\"\"\nnative a at <k> via kernel\nfake\nend\n\"\"\"\nnative a at <k> via kernel\nrealize open\nend\n";
        assert_eq!(scene(src, "a").unwrap(), "realize open\n");
        assert!(scene(&src.repeat(2), "a").is_err());
        assert!(scene(src.trim_end_matches("end\n"), "a").is_err());
        assert!(scene(src, "other").is_err());
    }

    #[test]
    fn study_reads_its_bindings_and_refuses_with_location() {
        let src = "study s at <q> as conditional\n  from c\n  name \"n\"\n  premise \"p\"\n  limit \"l\"\n  given a = @count\n  calc b = a / 3\n  check b < 1\nend\n";
        let facts = BTreeMap::from([("count".into(), Value::int(2))]);
        assert_eq!(
            study(src, "s", &facts).unwrap(),
            "study\ts\tconditional\tq\t1\nbinding\ts.a\tInteger\t@count\nbinding\ts.b\tNumber\ta / 3\ncalc\ts\tb\t2/3\ta / 3\ncheck\ts\tpass\tb < 1\n"
        );
        assert!(study(&src.replace("b <", "b >"), "s", &facts)
            .unwrap_err()
            .contains("s line 8"));
        assert!(study(&src.replace("@count", "2"), "s", &facts).is_err());
        assert!(study(&src.replace("calc b", "calc a"), "s", &facts).is_err());
        assert!(study(src, "s", &BTreeMap::new()).is_err());
    }
}
