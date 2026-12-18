//! A read-only application of R01's relational operators to one outer
//! certificate at a time. There is no cross-history pairing.
use super::{lines, lookup, relation::ident, Cell, Kind, Result, Table, Tables};

pub(crate) struct Projection {
    relations: Vec<Vec<String>>,
    observation: [String; 3],
}
impl Projection {
    pub(crate) fn compile(plan: &str) -> Result<Self> {
        let mut rows = lines(plan);
        if rows.next().map(|(_, s)| s) != Some("scope returns") {
            return Err("expected scope returns".into());
        }
        let mut relations = Vec::new();
        let mut observation = None;
        while let Some((i, row)) = rows.next() {
            if i > 64 || row.len() > 1024 {
                return Err("return projection limit".into());
            }
            let words = row.split_whitespace().collect::<Vec<_>>();
            match words.as_slice() {
                ["relation", name, "=", _, _, ..] if observation.is_none() => {
                    ident(name)?;
                    relations.push(words.into_iter().map(str::to_owned).collect());
                }
                ["observe", name, a, b] if observation.is_none() => {
                    observation = Some([name.to_string(), a.to_string(), b.to_string()]);
                }
                ["end"] if rows.next().is_none() => {
                    return Ok(Self {
                        relations,
                        observation: observation.ok_or("missing port projection")?,
                    });
                }
                _ => return Err(format!("invalid return projection at {i}")),
            }
        }
        Err("unclosed return projection".into())
    }

    pub(crate) fn read(&self, signs: [bool; 4]) -> Result<Option<[u8; 4]>> {
        let mut legs = Table::with(&[("port", Kind::Id), ("outward", Kind::Number)]);
        for (i, s) in signs.into_iter().enumerate() {
            legs.rows.push(vec![
                Cell::Label(i.to_string()),
                Cell::num(if s { 1 } else { -1 }),
            ]);
        }
        let mut tables = Tables::from([("legs".to_owned(), legs)]);
        for row in &self.relations {
            let op = row[4..].iter().map(String::as_str).collect::<Vec<_>>();
            let t = lookup(&tables, &row[3])?.derive(&tables, &op)?;
            if t.columns.len() > 16
                || t.rows.len() > 256
                || tables.insert(row[1].clone(), t).is_some()
            {
                return Err("repeated or oversized return relation".into());
            }
        }
        let [name, left, right] = &self.observation;
        let t = lookup(&tables, name)?;
        let (i, j) = (t.index(left)?, t.index(right)?);
        if i == j || t.columns[i].1 != Kind::Id || t.columns[j].1 != Kind::Id {
            return Err("expected two distinct port fields".into());
        }
        if t.rows.len() != 4 {
            return Ok(None);
        }
        let mut mates = [4u8; 4];
        for r in &t.rows {
            let (a, b) = (port(&r[i])?, port(&r[j])?);
            if a == b || mates[a] != 4 {
                return Ok(None);
            }
            mates[a] = b as u8;
        }
        Ok((0..4)
            .all(|k| mates[mates[k] as usize] as usize == k)
            .then_some(mates))
    }
}
fn port(id: &Cell) -> Result<usize> {
    let Cell::Label(s) = id else {
        return Err("expected port".into());
    };
    s.parse::<usize>()
        .ok()
        .filter(|&i| i < 4)
        .ok_or_else(|| "unknown port".into())
}
