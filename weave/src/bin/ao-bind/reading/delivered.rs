//! A passive port for a separate single-hop E2 experiment. The producer
//! verifies the live fold against its receipt. Here we can check structure
//! and arithmetic, but cannot authenticate the sender from a digest.
use super::{ident, lines, Cell, Kind, Reader, Result, Table};
use std::{collections::BTreeMap, fmt::Write};

fn number(s: &str) -> Result<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|v| v.to_string() == s)
        .ok_or_else(|| "expected canonical unsigned integer".into())
}

fn point(v: &str) -> Result<u8> {
    if v.len() != 4 || !v.bytes().all(|b| matches!(b, b'0' | b'1')) {
        return Err("invalid E2 vertex".into());
    }
    u8::from_str_radix(v, 2).map_err(|_| "invalid vertex".into())
}

// The sending owner has a contiguous local history before the fold. The
// receiver's causal jump does not authorize interpolation of missing cuts.
fn prefix(tokens: &str, depth: u64, first: u64, hinge: u64, post: u8) -> Result<()> {
    let steps = tokens.split(',').collect::<Vec<_>>();
    if steps.len() != depth as usize
        || first == 0
        || first >= hinge
        || hinge >= depth
        || hinge != first + 1
    {
        return Err("invalid return window".into());
    }
    let mut vertex = 0;
    for step in &steps {
        match step.as_bytes() {
            [b'+' | b'-', n @ b'1'..=b'4'] => vertex ^= 1 << (n - b'1'),
            b"0_H" | b"0_D" => (),
            _ => return Err("invalid sender token".into()),
        }
    }
    let start = steps[first as usize - 1].as_bytes();
    let end = steps[depth as usize - 1].as_bytes();
    if vertex != post
        || start.len() != 2
        || end.len() != 2
        || start[0] == end[0]
        || start[1] != end[1]
        || steps[hinge as usize - 1] != "0_H"
        || steps[hinge as usize..steps.len() - 1]
            .iter()
            .any(|&x| x != "0_D")
    {
        return Err("inconsistent return and post-fold vertex".into());
    }
    Ok(())
}

pub(crate) fn render(receipts: &str, plan: &str) -> Result<String> {
    if !receipts.ends_with('\n') || receipts.contains('\r') || receipts.len() > 1_048_576 {
        return Err("incomplete or oversized delivery ledger".into());
    }
    let mut input = receipts.lines();
    let fields = input
        .next()
        .unwrap_or_default()
        .split('\t')
        .collect::<Vec<_>>();
    let ["bench", budget, depth, total, delivered] = fields[..] else {
        return Err("expected delivery bench".into());
    };
    let cost = (budget != "unbound").then(|| number(budget)).transpose()?;
    let (depth, total, delivered) = (number(depth)?, number(total)?, number(delivered)?);
    if !(1..=12).contains(&depth) || total == 0 || delivered > total {
        return Err("invalid delivery frontier".into());
    }
    use Kind::{Id, Number};
    let mut receipt = Table::with(&[
        ("branch", Id),
        ("issued", Number),
        ("received", Number),
        ("recipient", Id),
        ("pressure", Number),
        ("exo", Number),
    ]);
    let mut expected = BTreeMap::new();
    let mut last = 0;
    let mut source = None;
    for row in input {
        let fields = row.split('\t').collect::<Vec<_>>();
        let ["receipt", branch, first, end, issued, received, "exo/E2", recipient, pressure, exo, post_cut, post, arrival, boundary, sender, hinge, tokens, digest] =
            fields[..]
        else {
            return Err("expected complete E2 receipt".into());
        };
        ident(boundary)?;
        let (id, from, to) = (number(branch)?, number(sender)?, number(recipient)?);
        let (p, x) = (number(pressure)?, number(exo)?);
        if !(last < id && id <= total)
            || !(1..=64).contains(&from)
            || !(1..=64).contains(&to)
            || from == to
            || source.replace(from).is_some_and(|old| old != from)
            || number(end)? != depth
            || number(issued)? != depth + 1
            || post_cut != issued
            || number(received)? <= depth + 1
            || point(arrival)?.count_ones() != 1
            || x == 0
            || cost.and_then(|c| p.checked_sub(c)) != Some(x)
            || digest.len() != 16
            || !digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            || digest == "0000000000000000"
        {
            return Err("invalid or repeated delivery witness".into());
        }
        last = id;
        let first_cut = number(first)?;
        prefix(tokens, depth, first_cut, number(hinge)?, point(post)?)?;
        // reserve_e2 admits this profile only when the entire return and
        // the later fold lie inside the window. Its existing standing
        // burden thus covers two edges, one hinge and every recorded dwell.
        if p != 3 * (depth + 1 - first_cut) {
            return Err("delivery pressure disagrees with the parent span".into());
        }
        let (count, amount) = expected
            .entry((issued, received, recipient))
            .or_insert((0u64, 0u128));
        *count += 1;
        *amount += u128::from(x);
        receipt.rows.push(vec![
            Cell::Label(branch.into()),
            Cell::num(number(issued)?.into()),
            Cell::num(number(received)?.into()),
            Cell::Label(recipient.into()),
            Cell::num(p.into()),
            Cell::num(x.into()),
        ]);
    }
    if delivered != receipt.rows.len() as u64 {
        return Err("missing or extra E2 receipt".into());
    }
    let mut frontier = Table::with(&[
        ("total", Number),
        ("delivered", Number),
        ("recorded", Number),
    ]);
    frontier.rows.push(vec![
        Cell::num(total.into()),
        Cell::num(delivered.into()),
        Cell::num(receipt.rows.len() as i128),
    ]);
    let mut r = Reader {
        source: "",
        tables: Default::default(),
        facts: Default::default(),
        studied: Default::default(),
        evidence: String::new(),
        cells: 0,
    };
    r.bind("frontier", frontier, "terminal branches")?;
    r.bind("receipt", receipt, "delivered single-hop E2 links")?;
    // This subscription requires a count and an exo fold, even on empty
    // support where an incorrect choice of column could pass vacuously.
    let mut rows = lines(plan);
    if rows.next().map(|(_, s)| s) != Some("scope deliveries") {
        return Err("expected scope deliveries".into());
    }
    let mut observed = false;
    let mut closed = false;
    for (i, line) in rows {
        if closed || i > 64 || line.len() > 1024 {
            return Err("unexpected delivery material".into());
        }
        let parts = line.split_whitespace().collect::<Vec<_>>();
        match parts.as_slice() {
            ["check", "frontier", ..] if !observed => r.read(&parts)?,
            ["relation", "emission", "=", "receipt", "fold", "by", "issued", "received", "recipient", "count", "as", "branches", "sum", "exo", "as", "amount"]
                if !observed =>
            {
                r.read(&parts)?
            }
            ["observe", "emission", "issued", "received", "recipient", "branches", "amount"]
                if !observed =>
            {
                r.evidence.clear();
                r.read(&parts)?;
                observed = true;
            }
            ["end"] if observed => closed = true,
            _ => return Err(format!("invalid delivery projection on line {i}")),
        }
    }
    let mut check = String::new();
    for ((issue, receive, to), (n, x)) in expected {
        writeln!(check, "emission\t{issue}\t{receive}\t{to}\t{n}\t{x}").unwrap();
    }
    if !closed || r.evidence != check {
        return Err("unverified delivery projection".into());
    }
    Ok(format!("{receipts}{}", r.evidence))
}

#[cfg(test)]
mod tests {
    use super::*;
    const PLAN: &str = include_str!("../../../../main/book/r04/emissions.ao");
    const RECORD: &str = "bench\t6\t3\t21\t1\n\
        receipt\t9\t1\t3\t4\t5\texo/E2\t2\t9\t3\t4\t0000\t0001\tI\t1\t2\t+1,0_H,-1\t0123456789abcdef\n";

    #[test]
    fn delivery_tracks_alternatives_and_preserves_empty_support() {
        assert_eq!(
            render(RECORD, PLAN).unwrap(),
            format!("{RECORD}emission\t4\t5\t2\t1\t3\n")
        );
        let other = "receipt\t12\t1\t3\t4\t5\texo/E2\t2\t9\t3\t4\t0000\t0001\tI\t1\t2\t-1,0_H,+1\t1123456789abcdef\n";
        let pair = format!("{}{other}", RECORD.replace("21\t1", "21\t2"));
        assert_eq!(
            render(&pair, PLAN).unwrap(),
            format!("{pair}emission\t4\t5\t2\t2\t6\n")
        );
        let split = pair.replace("12\t1\t3\t4\t5\texo/E2\t2", "12\t1\t3\t4\t5\texo/E2\t3");
        assert_eq!(
            render(&split, PLAN).unwrap(),
            format!("{split}emission\t4\t5\t2\t1\t3\nemission\t4\t5\t3\t1\t3\n")
        );
        assert!(render(&pair.replace("receipt\t12", "receipt\t9"), PLAN).is_err());
        for cost in ["unbound", "9"] {
            let empty = format!("bench\t{cost}\t3\t21\t0\n");
            assert_eq!(render(&empty, PLAN).unwrap(), empty);
            assert!(render(&empty, &PLAN.replace("sum exo", "sum pressure")).is_err());
        }
    }

    #[test]
    fn delivery_rejects_broken_witnesses_before_publication() {
        for (source, dest) in [
            ("bench\t6", "bench\tunbound"),
            ("bench\t6", "bench\t5"),
            ("2\t9\t3\t4", "2\t12\t6\t4"),
            ("21\t1", "21\t0"),
            ("receipt\t9", "receipt\t22"),
            ("exo/E2", "endo/E2"),
            ("4\t5", "4\t4"),
            ("0000", "0010"),
            ("0001", "0011"),
            ("I\t1", "I\t2"),
            ("0_H", "0_D"),
            ("-1", "+1"),
            ("abcdef", "abcxyz"),
            ("I\t1", "<script>\t1"),
        ] {
            assert!(
                render(&RECORD.replace(source, dest), PLAN).is_err(),
                "{source} to {dest}"
            );
        }
        assert!(render(RECORD.trim_end(), PLAN).is_err());
        assert!(render("bench\t6\t3\t21\t1\n", PLAN).is_err());
        for bad in [
            PLAN.replace("sum exo", "sum pressure"),
            PLAN.replace("branches amount", "amount branches"),
            PLAN.replace("delivered <= total", "delivered == total"),
            PLAN.replace("end\n", ""),
        ] {
            assert!(render(RECORD, &bad).is_err());
        }
    }
}
