//! A first finite occurrence. No topology support class, inventory or time law.
//! Passive triple-quoted blocks use AO's existing delimiters on separate lines.
use crate::wiring::{name, read_window, signed_axis};
use afc_core::{HalfOpenWindow, OctalAnchor};

pub fn tangle(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut open = None;
    for (i, line) in text.lines().enumerate() {
        if line.trim() == "\"\"\"" {
            open = if open.is_none() { Some(i + 1) } else { None };
        } else if line.contains("\"\"\"") {
            return Err(format!(
                "line {}: put documentation delimiters on separate lines",
                i + 1
            ));
        } else if open.is_none() {
            out.push_str(line);
        }
        out.push('\n');
    }
    if let Some(i) = open {
        return Err(format!("line {i}: unclosed documentation"));
    }
    Ok(out)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Setup {
    pub owner: String,
    pub anchor: OctalAnchor,
    pub signed: i8,
    pub domain: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct View {
    pub scope: String,
    pub window: HalfOpenWindow,
    pub readings: Vec<Pattern>,
    pub projections: Vec<(String, Kind)>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Pattern {
    pub label: String,
    pub mirror: bool,
    pub extra_dwell: bool,
}
fn ident(s: &str) -> bool {
    s.len() <= 48 && name(s) && !matches!(s, "Null" | "distinction" | "realize" | "domain" | "open")
}

fn parse_pattern(text: &str) -> Result<Pattern, &'static str> {
    let (label, expr) = text
        .strip_suffix(']')
        .and_then(|s| s.split_once('['))
        .ok_or("expected a named read")?;
    if !ident(label) {
        return Err("invalid observation label");
    }
    let terms = expr.split('|').map(str::trim).collect::<Vec<_>>();
    let (dwell, last) = match terms.as_slice() {
        ["ε" | "eps", "0_H", s] => (false, *s),
        ["ε" | "eps", "0_H", "0_D*", s] => (true, *s),
        _ => return Err("expected a sign, structural hinge, optional dwell star and last sign"),
    };
    let mirror = match last {
        "-ε" | "−ε" | "-eps" => true,
        "ε" | "eps" => false,
        _ => return Err("unbound final sign"),
    };
    Ok(Pattern {
        label: label.to_string(),
        mirror,
        extra_dwell: dwell,
    })
}

/// All of these read a single already-bound lineage. They cannot enter Setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Closure,
    Monon,
    Reclosure,
    Wave,
    Wavelet,
    Bip(Selection),
}
pub const MAX_READS: usize = 8;
pub const MAX_CUTS: i64 = 12;

/// A passive union of ending-cut intervals. Every fresh return is visited
/// once on its own lineage, even when several intervals contain its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection(u16);

impl Selection {
    pub fn contains(self, k: i64) -> bool {
        (1..=MAX_CUTS).contains(&k) && self.0 & (1 << k) != 0
    }
    fn parse(raw: &str, window: HalfOpenWindow) -> Result<Self, &'static str> {
        let mut bits = 0;
        for term in raw.split('∪') {
            let (u, v) = crate::wiring::interval(term, '(')?;
            if u < window.start() || v > window.end() {
                return Err("bip window outside retained history");
            }
            for cut in u + 1..=v {
                bits |= 1 << cut
            }
        }
        Ok(Self(bits))
    }
}

fn projection(
    expr: &str,
    owner: &str,
    window: HalfOpenWindow,
    earlier: &[(String, Kind)],
) -> Result<Kind, &'static str> {
    use Kind::*;
    let (op, argument) = expr
        .strip_suffix(')')
        .and_then(|s| s.split_once('('))
        .ok_or("expected observation(argument)")?;
    let (key, clip) = argument
        .split_once(',')
        .map_or((argument, None), |(k, v)| (k, Some(v)));
    let key = key.trim();
    let prior = earlier.iter().find(|(n, _)| n == key).map(|(_, ty)| *ty);
    match (op.trim(), prior, clip) {
        ("closure", None, None) if key == owner => Ok(Closure),
        ("monon", Some(Closure), None) => Ok(Monon),
        ("reclosure", Some(Closure), None) => Ok(Reclosure),
        ("wave", Some(Reclosure), None) => Ok(Wave),
        ("wavelet", Some(Wave), None) => Ok(Wavelet),
        ("bip", Some(Reclosure), Some(raw)) => Ok(Bip(Selection::parse(raw, window)?)),
        _ => Err("unknown read or invalid dependency"),
    }
}

pub fn compile(code: &str) -> Result<(Setup, View), String> {
    let mut owner = None;
    let mut opened = false;
    let mut domain = None;
    let mut seed = None;
    let mut scope: Option<(&str, HalfOpenWindow)> = None;
    let mut projections: Vec<(String, Kind)> = vec![];
    let mut observations: Vec<Pattern> = vec![];
    for (i, line) in code.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let err = |why: &str| format!("line {}: {why}", i + 1);
        if line.starts_with(char::is_whitespace) || line.contains('\t') {
            return Err(err("unexpected indentation"));
        }
        if line == "realize open" && owner.is_some() && !opened {
            opened = true;
        } else if let Some(chars) = line.strip_prefix("domain ") {
            if !opened || seed.is_some() || domain.is_some() {
                return Err(err("misplaced or repeated domain"));
            }
            domain = Some(chars.to_string());
        } else if let Some((at, right)) = line.split_once("=>").or_else(|| line.split_once('⇒')) {
            let Some((scope_name, window)) = scope else {
                return Err(err("unbound read"));
            };
            if at.trim() != scope_name {
                return Err(err("scope mismatch"));
            }
            let read = right
                .trim()
                .strip_prefix("observe ")
                .ok_or_else(|| err("passive observe required"))?
                .trim();
            let label = read.split(['=', '[']).next().unwrap_or("").trim();
            if !ident(label)
                || matches!(
                    label,
                    "anchor"
                        | "scope"
                        | "owner"
                        | "k"
                        | "id"
                        | "parent"
                        | "token"
                        | "before"
                        | "after"
                        | "start"
                        | "hinge"
                        | "tip"
                        | "bip"
                        | "flip"
                        | "read"
                )
                || Some(label) == owner
                || label == scope_name
                || observations.iter().any(|v| v.label == label)
                || projections.iter().any(|(n, _)| n == label)
                || observations.len() + projections.len() >= MAX_READS
            {
                return Err(err("invalid, duplicate or excessive observation"));
            }
            if let Some((_, rhs)) = read.split_once('=') {
                let ty = projection(
                    rhs.trim(),
                    owner.ok_or_else(|| err("no owner"))?,
                    window,
                    &projections,
                )
                .map_err(|m| err(m))?;
                projections.push((label.into(), ty));
            } else {
                observations.push(parse_pattern(read).map_err(|m| err(m))?);
            }
        } else {
            let (address, rhs) = line
                .split_once("|-")
                .or_else(|| line.split_once('⊢'))
                .or_else(|| line.split_once("|−"))
                .ok_or_else(|| err("expected Fractal address"))?;
            let address = address.trim();
            let rhs = rhs.trim();
            if let Some(n) = rhs.strip_prefix("distinction ") {
                if owner.is_some() || address != "00_8" || !ident(n) {
                    return Err(err("expected one named first distinction at 00_8"));
                }
                owner = Some(n);
            } else if !opened || !matches!(address, "0" | "00_8") {
                return Err(err("unbound local address or missing realization"));
            } else if let Some(body) = rhs.strip_prefix("initial ") {
                let (n, sgn) = body
                    .split_once(' ')
                    .ok_or_else(|| err("missing initial edge"))?;
                if seed.is_some() || Some(n) != owner {
                    return Err(err("misbound or repeated initial edge"));
                }
                seed = Some(signed_axis(sgn).map_err(|m| err(m))?);
            } else {
                let (n, u, v) = read_window(rhs).map_err(|m| err(m))?;
                if seed.is_none()
                    || scope.is_some()
                    || Some(n) == owner
                    || !ident(n)
                    || u != 0
                    || v > MAX_CUTS
                {
                    return Err(err(
                        "one fresh scope from cut zero through at most cut twelve required",
                    ));
                }
                scope = Some((
                    n,
                    HalfOpenWindow::new(u, v).ok_or_else(|| err("invalid window"))?,
                ));
            }
        }
    }
    let (key, window) = scope.ok_or("missing window")?;
    Ok((
        Setup {
            owner: owner.ok_or("missing distinction")?.into(),
            anchor: OctalAnchor::ROOT,
            signed: seed.ok_or("missing contrast")?,
            domain,
        },
        View {
            scope: key.into(),
            window,
            readings: observations,
            projections,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    const CODE: &str =
        "00_8 |- distinction d\nrealize open\n0 |- initial d -2\n0 ⊢ (R, ∂_T R, (0,4])";
    #[test]
    fn clips_are_pure_and_half_open() {
        let base = format!("{CODE}\nR => observe A = closure(d)\nR => observe B = reclosure(A)");
        let (setup, v) = compile(&format!(
            "{base}\nR => observe X = bip(B, (0,1] ∪ (2,4] ∪ (3,4])"
        ))
        .unwrap();
        assert_eq!(setup, compile(CODE).unwrap().0);
        let Kind::Bip(clip) = v.projections[2].1 else {
            panic!()
        };
        assert_eq!(
            (0..=5).filter(|k| clip.contains(*k)).collect::<Vec<_>>(),
            vec![1, 3, 4]
        );
        for bad in [
            "id = monon(A)",
            "X = bip(B, (0,1] ∪ (1,5])",
            "Y = bip(A, (0,1])",
            "read = closure(d)",
            "N = wavelet(B)",
        ] {
            assert!(compile(&format!("{base}\nR => observe {bad}")).is_err());
        }
    }
    #[test]
    fn reading_is_detached() {
        let (s, v) = compile(CODE).unwrap();
        let a = compile(&format!("{CODE}\nR => observe M[ε | 0_H | 0_D* | -ε]")).unwrap();
        assert_eq!(s, a.0);
        assert_ne!(v, a.1);
        assert_eq!(s.signed, -2);
        assert_eq!(s.anchor, OctalAnchor::ROOT);
    }
    #[test]
    fn no_mixed_zeros_or_answers() {
        for invalid in ["Null", "0_H", "0000", "0_D", "01_8", "0"] {
            assert!(compile(&CODE.replace("00_8", invalid)).is_err())
        }
        for bad in [
            "R => observe M[ε | 0_D | -ε]",
            "R => observe d[eps | 0_H | -eps]",
            "0|- initial d -2",
            "R => commit M",
            "R => observe M[ε | -ε]",
            "lag 1",
        ] {
            assert!(compile(&format!("{CODE}\n{bad}")).is_err())
        }
        assert!(tangle("\"\"\"\n0 |- initial d -1").is_err());
    }
}
