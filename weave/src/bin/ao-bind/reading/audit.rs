//! Compare competing representatives of an equivalence class.
//! Sparse support may omit a zero cell, never a conditioning denominator.
use super::{
    relation::{key, Cell, Key, Kind, Table},
    Result,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

#[derive(Default)]
struct Law {
    total: i128,
    masses: BTreeMap<Key, i128>,
}
impl Law {
    fn disagreement(&self, other: &Self) -> Result<Option<(Key, i128, i128)>> {
        let cells: BTreeSet<_> = self.masses.keys().chain(other.masses.keys()).collect();
        for c in cells {
            let a = self.masses.get(c).copied().unwrap_or(0);
            let b = other.masses.get(c).copied().unwrap_or(0);
            let l = a.checked_mul(other.total).ok_or("cross product overflow")?;
            let r = b.checked_mul(self.total).ok_or("cross product overflow")?;
            if l != r {
                return Ok(Some((c.clone(), a, b)));
            }
        }
        Ok(None)
    }
}

// A deterministic response is a point mass. Both comparisons use the
// same partition and equality operation. Name the higher mass first
// at the distinguishing coordinate to fix the sign of the residual.
pub(super) fn compare(name: &str, t: &Table, args: &[&str], out: &mut String) -> Result<Table> {
    let (by, terms) = args.split_once_word("across")?;
    let (owner, terms) = terms.split_first().ok_or("expected representative")?;
    let groups = t.indices(by)?;
    let member = t.index(owner)?;
    let (bins, weights) = match terms {
        ["compare", flags @ ..] => (t.indices(flags)?, None),
        ["at", rest @ ..] => {
            let (fields, ratio) = rest.split_once_word("compare")?;
            let [n, "/", d] = ratio else {
                return Err("expected numerator / denominator".into());
            };
            (t.indices(fields)?, Some((t.number(n)?, t.number(d)?)))
        }
        _ => return Err("expected response or distribution".into()),
    };
    let mut classes: BTreeMap<Key, BTreeMap<String, Law>> = BTreeMap::new();
    for row in &t.rows {
        let (n, d) = if let Some((i, j)) = weights {
            (row[i].value()?.as_int()?, row[j].value()?.as_int()?)
        } else {
            (1, 1)
        };
        if n < 0 || d <= 0 || n > d {
            return Err("unbound or invalid conditional mass".into());
        }
        let law = classes
            .entry(key(row, &groups))
            .or_default()
            .entry(row[member].to_string())
            .or_default();
        if (law.total != 0 && law.total != d) || law.masses.insert(key(row, &bins), n).is_some() {
            return Err("repeated cell or inconsistent support".into());
        }
        law.total = d;
    }
    if classes.is_empty() {
        return Err("unbound comparison on empty support".into());
    }
    let mut first = Table::with(&[
        ("leftCount", Kind::Number),
        ("leftTotal", Kind::Number),
        ("rightCount", Kind::Number),
        ("rightTotal", Kind::Number),
    ]);
    let (mut merged, mut conflicts) = (0, 0);
    for (class, family) in &classes {
        for law in family.values() {
            if law
                .masses
                .values()
                .try_fold(0i128, |s, &n| s.checked_add(n))
                != Some(law.total)
            {
                return Err("incomplete conditional row".into());
            }
        }
        if family.len() < 2 {
            continue;
        }
        merged += 1;
        let (a, l) = family.first_key_value().unwrap();
        for (b, r) in family.iter().skip(1) {
            if let Some((cell, i, j)) = l.disagreement(r)? {
                conflicts += 1;
                if first.rows.is_empty() {
                    let (mut left, mut right) = ((a, i, l.total), (b, j, r.total));
                    if i * r.total < j * l.total {
                        std::mem::swap(&mut left, &mut right)
                    }
                    let ((x, n, d), (y, m, e)) = (left, right);
                    writeln!(
                        out,
                        "witness\t{name}\t{}\t{}\t{x}\t{n}\t{d}\t{y}\t{m}\t{e}\t{}",
                        class.join(","),
                        cell.join(","),
                        n * e - m * d
                    )
                    .unwrap();
                    first
                        .rows
                        .push(vec![Cell::num(n), Cell::num(d), Cell::num(m), Cell::num(e)]);
                }
                break;
            }
        }
    }
    writeln!(
        out,
        "audit\t{name}\t{}\t{merged}\t{conflicts}",
        classes.len()
    )
    .unwrap();
    Ok(first)
}
trait SplitWord {
    fn split_once_word(&self, w: &str) -> Result<(&Self, &Self)>;
}
impl SplitWord for [&str] {
    fn split_once_word(&self, w: &str) -> Result<(&Self, &Self)> {
        let i = self
            .iter()
            .position(|&s| s == w)
            .ok_or_else(|| format!("expected {w}"))?;
        Ok((&self[..i], &self[i + 1..]))
    }
}
