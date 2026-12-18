//! Structural checks on one local scan. IDs name occurrences, never paths.
//! This reader cannot admit alternatives or certify an unreported return.
use std::collections::{BTreeMap, BTreeSet};

const HEADER: &str = "k\tid\tparent\ttoken\tbefore\tafter\ttip\tbip\tflip\n";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Event {
    pub k: usize,
    pub id: u64,
    pub parent: u64,
    pub token: String,
    pub before: String,
    pub after: String,
    pub tip: u8,
    pub bip: u8,
    pub flip: u8,
}

fn vertex(s: &str) -> Result<u8, &'static str> {
    if s.len() != 4 || !s.bytes().all(|b| matches!(b, b'0' | b'1')) {
        return Err("expected four binary digits");
    }
    u8::from_str_radix(s, 2).map_err(|_| "invalid vertex")
}

fn flag(s: &str) -> Result<u8, &'static str> {
    match s {
        "0" => Ok(0),
        "1" => Ok(1),
        _ => Err("nonbinary flag"),
    }
}

fn parse(line: &str) -> Result<Event, &'static str> {
    let fields: Vec<_> = line.split('\t').collect();
    let [k, id, parent, token, before, after, tip, bip, flip] = fields[..] else {
        return Err("expected nine fields");
    };
    if ![k, id, parent]
        .iter()
        .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("expected unsigned decimal fields");
    }
    let k = k.parse().map_err(|_| "invalid cut")?;
    let id = id.parse().map_err(|_| "invalid id")?;
    let parent = parent.parse().map_err(|_| "invalid parent")?;
    let (tip, bip, flip) = (flag(tip)?, flag(bip)?, flag(flip)?);
    Ok(Event {
        k,
        id,
        parent,
        token: token.into(),
        before: before.into(),
        after: after.into(),
        tip,
        bip,
        flip,
    })
}

fn shape(e: &Event, horizon: usize) -> Result<(), &'static str> {
    let Event {
        k,
        id,
        parent,
        tip,
        bip,
        flip,
        ref token,
        ref before,
        ref after,
    } = *e;
    if !(1..=horizon).contains(&k) || id == 0 || (k == 1) != (parent == 0) {
        return Err("cut, id or root out of bounds");
    }
    if flip > bip || bip > tip || tip > 1 {
        return Err("inconsistent return flags");
    }
    let delta = vertex(before)? ^ vertex(after)?;
    match token.as_bytes() {
        b"0_H" | b"0_D" if delta == 0 && tip == 0 => (),
        [b'+' | b'-', axis @ b'1'..=b'4'] if delta == 1 << (axis - b'1') => (),
        _ => return Err("token disagrees with Q4 endpoints or flags"),
    }
    Ok(())
}

pub(super) fn validate(text: &str, horizon: usize) -> Result<Vec<Event>, String> {
    if !(1..=8).contains(&horizon) {
        return Err("local horizon outside 1..=8".into());
    }
    let body = text
        .strip_prefix(HEADER)
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or("expected prefix header and LF records")?;
    let mut rows = body
        .split('\n')
        .enumerate()
        .map(|(n, line)| parse(line).map_err(|why| format!("prefix line {}: {why}", n + 2)))
        .collect::<Result<Vec<_>, _>>()?;
    rows.sort_unstable_by_key(|e| (e.k, e.id));
    validate_ordered(&rows, horizon)?;
    Ok(rows)
}

pub(super) fn validate_ordered(rows: &[Event], horizon: usize) -> Result<(), String> {
    if !(1..=8).contains(&horizon)
        || rows
            .windows(2)
            .any(|p| (p[0].k, p[0].id) >= (p[1].k, p[1].id))
    {
        return Err("invalid horizon or unordered occurrences".into());
    }
    if rows.iter().filter(|e| e.k == 1).count() != 1 || rows.last().map(|e| e.k) != Some(horizon) {
        return Err("expected one seed and the declared horizon".into());
    }
    // Audit the shape of evidence only. Never replay the owner's gates
    // or infer a tip from the geometry of a pair.
    let mut seen = BTreeMap::<u64, &Event>::new();
    let mut siblings = BTreeSet::new();
    for e in rows {
        shape(e, horizon).map_err(|why| format!("occurrence {}: {why}", e.id))?;
        if e.k > 1 {
            let p = seen
                .get(&e.parent)
                .ok_or_else(|| format!("missing parent at {}", e.id))?;
            if p.k + 1 != e.k || p.after != e.before {
                return Err(format!("broken parent link at {}", e.id));
            }
        }
        if seen.insert(e.id, e).is_some() {
            return Err(format!("duplicate prefix id {}", e.id));
        }
        if !siblings.insert((e.parent, &e.token)) {
            return Err(format!("duplicate sibling token at {}", e.id));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: &str = "1\t80\t0\t+1\t0000\t0001\t0\t0\t0\n";
    const HINGE: &str = "2\t9\t80\t0_H\t0001\t0001\t0\t0\t0\n";
    const TIP: &str = "3\t4\t9\t-1\t0001\t0000\t1\t0\t0\n";

    #[test]
    fn order_and_identity_are_independent() {
        let data = format!("{HEADER}{TIP}{HINGE}{SEED}3\t2\t9\t+1\t0001\t0000\t0\t0\t0\n");
        let v = validate(&data, 3).unwrap();
        assert_eq!(v.iter().map(|e| e.id).collect::<Vec<_>>(), [80, 9, 2, 4]);
        assert_eq!((v[2].tip, v[3].tip), (0, 1));
    }

    #[test]
    fn malformed_scans_are_refused() {
        let valid = format!("{HEADER}{SEED}{HINGE}{TIP}");
        for bad in [
            valid.replace('\n', "\r\n"),
            valid.trim_end().to_owned(),
            valid.replace(HINGE, ""),
            valid.replace("3\t4\t9", "3\t80\t9"),
            valid.replace("3\t4\t9", "3\t4\t80"),
            valid.replace("0_H", "0_X"),
            valid.replace("-1", "-3"),
            valid.replace("0_H\t0001\t0001", "0_H\t0000\t0000"),
            valid.replace("1\t0\t0\n", "0\t1\t0\n"),
            format!("{valid}{}", TIP.replace("3\t4", "3\t5")),
        ] {
            assert!(validate(&bad, 3).is_err(), "{bad}");
        }
        for h in [0, 2, 4, 9] {
            assert!(validate(&valid, h).is_err());
        }
    }
}
