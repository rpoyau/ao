//! Evaluate one complete Weave study in a fresh, read-only environment.
//! Only a named @fact can bring data from a carrier into the study. No
//! calculated value or check can become an input to a later carrier.
use super::expr::{self, Value};
use ao_runtime::ExactFrac as Q;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

type Result<T> = std::result::Result<T, String>;
type Facts = BTreeMap<String, i128>;

fn id(name: &str) -> bool {
    name.len() <= 64
        && name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && name.bytes().all(|c| c.is_ascii_alphanumeric())
}

fn literal(source: &str) -> Result<Q> {
    fn natural(n: &str) -> bool {
        !n.is_empty() && (n == "0" || !n.starts_with('0')) && n.bytes().all(|c| c.is_ascii_digit())
    }
    let (n, d) = source.split_once('/').unwrap_or((source, "1"));
    if source.len() > 256
        || !natural(n.strip_prefix(['-', '+']).unwrap_or(n))
        || !natural(d)
        || d == "0"
    {
        return Err("expected signed integer or fraction with positive denominator".into());
    }
    let parse = |s: &str| {
        s.parse::<i128>()
            .map_err(|_| "literal exceeds native range")
    };
    Q::try_new(parse(n)?, parse(d)?).map_err(|e| format!("fraction {e:?}"))
}

fn typed(source: &str, domain: &str) -> Result<Value> {
    let q = literal(source)?;
    let valid = match domain {
        "pos" => q.den == 1 && q.num > 0,
        "nat" => q.den == 1 && q.num >= 0,
        "integer" => q.den == 1,
        "positive" => q.num > 0,
        "nonnegative" => q.num >= 0,
        "share" => (0..=q.den).contains(&q.num),
        "sign" => q.den == 1 && matches!(q.num, -1 | 1),
        "rational" => true,
        _ => return Err(format!("unknown domain {domain}")),
    };
    if !valid {
        return Err(format!("{source} outside {domain}"));
    }
    Ok(Value::fraction(q))
}

pub(super) fn given(
    source: &str,
    domain: Option<&str>,
    native: bool,
    facts: &Facts,
) -> Result<Value> {
    if let Some(key) = source.strip_prefix('@') {
        if domain.is_some() || !id(key) {
            return Err("expected an untyped @fact".into());
        }
        return facts
            .get(key)
            .copied()
            .map(Value::int)
            .ok_or_else(|| format!("missing native fact @{key}"));
    }
    if native {
        return Err("native studies require @facts".into());
    }
    if let Some(domain) = domain {
        return typed(source, domain);
    }
    let components = source
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or("a supplied scalar needs a domain")?;
    let mut values = BTreeMap::new();
    for component in components.split(", ") {
        let (key, raw) = component
            .split_once(": ")
            .ok_or("expected a named component")?;
        if !id(key) || values.insert(key.to_owned(), literal(raw)?).is_some() {
            return Err("invalid or duplicate component".into());
        }
    }
    Value::components(values)
}

fn statement(line: &str) -> Result<(&str, &str)> {
    line.strip_prefix("  ")
        .and_then(|s| s.split_once(' '))
        .filter(|(_, text)| !text.is_empty() && !text.contains('\t'))
        .ok_or_else(|| "expected an indented statement".into())
}

pub(crate) fn evaluate(declaration: &str, facts: &Facts) -> Result<String> {
    let mut lines = declaration.lines();
    let header = lines
        .next()
        .ok_or("missing study")?
        .split(' ')
        .collect::<Vec<_>>();
    let ["study", name, "at", anchor, "as", basis] = header.as_slice() else {
        return Err("invalid study header".into());
    };
    if !id(name)
        || !matches!(*basis, "conditional" | "model" | "identity" | "native")
        || !(anchor.starts_with('<') && anchor.ends_with('>') && anchor.len() > 2)
        || lines.next_back() != Some("end")
    {
        return Err(format!("invalid study {name}"));
    }
    let native = *basis == "native";
    // Full JSON explanation syntax and graph membership are checked by the
    // book parser. Here they cannot be confused with executable statements.
    for key in ["from", "name", "premise", "limit"] {
        let (op, text) = statement(lines.next().ok_or("incomplete metadata")?)?;
        let valid = if key == "from" {
            let mut seen = BTreeSet::new();
            text.split(", ").all(|s| id(s) && seen.insert(s))
        } else {
            text.starts_with('"') && text.ends_with('"') && text.len() > 2
        };
        if op != key || !valid {
            return Err(format!("{name}: expected {key}"));
        }
    }

    let mut vars = BTreeMap::new();
    let mut out = String::new();
    let mut calculations = 0;
    let mut checks = 0;
    for (i, line) in lines.enumerate() {
        let error = |why: &str| format!("{name} line {}: {why} in {line}", i + 6);
        let (op, text) = statement(line).map_err(|e| error(&e))?;
        match op {
            "given" | "calc" if checks == 0 && vars.len() < 64 => {
                let (binding, source) = text
                    .split_once(" = ")
                    .ok_or_else(|| error("expected binding"))?;
                let (key, domain) = binding
                    .split_once(" as ")
                    .map_or((binding, None), |(k, d)| (k, Some(d)));
                if !id(key) || vars.contains_key(key) {
                    return Err(error("invalid or repeated binding"));
                }
                let value = match op {
                    "given" if calculations == 0 => given(source, domain, native, facts),
                    "calc" if domain.is_none() => {
                        if native && vars.is_empty() {
                            return Err(error("native study requires at least one @fact"));
                        }
                        calculations += 1;
                        expr::eval(source, &vars)
                    }
                    _ => return Err(error("unexpected domain or input after calculation")),
                }
                .map_err(|e| error(&e))?;
                writeln!(out, "{op}\t{name}\t{key}\t{value}\t{source}").unwrap();
                vars.insert(key.to_owned(), value);
            }
            "check" if calculations > 0 && checks < 64 => {
                if !text
                    .split(' ')
                    .any(|s| matches!(s, "==" | "!=" | "<" | "<=" | ">" | ">="))
                    || !expr::check(text, &vars).map_err(|e| error(&e))?
                {
                    return Err(error("failed check"));
                }
                checks += 1;
                writeln!(out, "check\t{name}\tpass\t{text}").unwrap();
            }
            _ => return Err(error("unexpected statement, order or size")),
        }
    }
    if checks == 0 {
        return Err(format!("{name}: need calculations followed by checks"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn study(basis: &str, statements: &str) -> String {
        format!("study s at <test> as {basis}\n  from c\n  name \"n\"\n  premise \"p\"\n  limit \"l\"\n  {statements}\nend\n")
    }

    #[test]
    fn signed_support_preserves_every_component() {
        let src = study("conditional", "given edge = {out: 1, back: -1, rest: 0}\n  given share as share = +2/6\n  calc flow = share * edge\n  calc closed = -flow + edge / 3\n  check closed == edge * 0\n  check edge != flow");
        let rows = evaluate(&src, &Facts::new()).unwrap();
        assert!(rows.contains("given\ts\tshare\t1/3\t+2/6\n"));
        assert!(rows.contains("calc\ts\tflow\t{back: -1/3, out: 1/3, rest: 0}\tshare * edge\n"));
        assert!(rows.contains("calc\ts\tclosed\t{back: 0, out: 0, rest: 0}\t-flow + edge / 3\n"));
        assert!(rows.contains("check\ts\tpass\tclosed == edge * 0\n"));
        for bad in [
            "flow * flow",
            "flow ^ 1",
            "flow + 0",
            "0 / edge",
            "flow / 0",
            "min(edge,flow)",
        ] {
            assert!(
                evaluate(&src.replace("-flow + edge / 3", bad), &Facts::new()).is_err(),
                "{bad}"
            );
        }
        for bad in [
            "out: 1, out: 1",
            "out: 1, back: -1, rest: x",
            "out: 1/0",
            "",
        ] {
            assert!(evaluate(
                &src.replace("out: 1, back: -1, rest: 0", bad),
                &Facts::new()
            )
            .is_err());
        }
    }

    #[test]
    fn incompatible_bases_and_unordered_comparisons_fail() {
        for test in ["a != b", "a + b == a", "a == 0", "a <= a", "a * b == 0"] {
            let src = study(
                "identity",
                &format!("given a = {{e: 0}}\n  given b = {{w: 0}}\n  calc c = a\n  check {test}"),
            );
            assert!(evaluate(&src, &Facts::new()).is_err(), "{test}");
        }
    }

    #[test]
    fn exact_domain_checks_and_literal_bounds() {
        for (domain, good, bad) in [
            ("pos", "4/2", "0"),
            ("nat", "0", "1/2"),
            ("integer", "-2", "3/2"),
            ("positive", "1/4", "-1"),
            ("nonnegative", "0", "-3/5"),
            ("share", "1", "5/4"),
            ("sign", "-1", "0"),
            ("rational", "-2/7", "1/-2"),
        ] {
            assert!(typed(good, domain).is_ok(), "{domain}");
            assert!(typed(bad, domain).is_err(), "{domain}");
        }
        for s in [
            "",
            "1/0",
            "+",
            "--1",
            "01",
            "2/01",
            "0/0",
            "1 + 2",
            "1/2/3",
            "- 1",
            &u128::MAX.to_string(),
        ] {
            assert!(literal(s).is_err(), "{s}");
        }
        assert!(typed("0", "unknown").is_err());
    }

    #[test]
    fn only_read_existing_native_facts_and_reject_bad_order() {
        let facts = Facts::from([("count".into(), 3)]);
        let src = study(
            "native",
            "given x = @count\n  calc y = x + 1\n  check y == 4",
        );
        assert_eq!(
            evaluate(&src, &facts).unwrap(),
            "given\ts\tx\t3\t@count\ncalc\ts\ty\t4\tx + 1\ncheck\ts\tpass\ty == 4\n"
        );
        assert!(evaluate(&src, &Facts::new()).is_err());
        for (old, new) in [
            ("x = @count", "x as nat = 3"),
            ("x = @count", "x = {a: 3}"),
            ("x = @count", "x as nat = @count"),
            ("y == 4", "y == 5"),
            ("calc y", "calc x"),
            ("calc y", "calc y as pos"),
            ("check y", "given z = @count\n  check y"),
            ("end", "  calc z = y\nend"),
            ("  check y == 4\n", ""),
        ] {
            assert!(evaluate(&src.replace(old, new), &facts).is_err(), "{new}");
        }
        let no_fact = study("native", "calc x = 3\n  check x == 3");
        assert!(evaluate(&no_fact, &facts).is_err());
        let untyped = study("model", "given x = 3\n  calc y = x\n  check y == 3");
        assert!(evaluate(&untyped, &facts).is_err());
    }
}
