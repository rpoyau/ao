//! Frame one verified read. No sampling, evaluation or carrier callback.
//! Stage under (owner, scope, revision), update only sealed cuts, and
//! discard the entire staging area on interruption or revision mismatch.
//! The last commit publishes the revision as a whole.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub(crate) fn render(
    receipt: &str,
    owner: u32,
    scope: u32,
    revision: u64,
) -> Result<String, String> {
    let mut lines = receipt
        .strip_suffix('\n')
        .ok_or("unterminated receipt")?
        .split('\n');
    let header = lines
        .next()
        .ok_or("missing scope")?
        .split('\t')
        .collect::<Vec<_>>();
    let ["scope", name, horizon, size] = header[..] else {
        return Err("bad scope header".into());
    };
    let end = horizon.parse::<usize>().map_err(|_| "invalid horizon")?;
    let expected = size.parse::<usize>().map_err(|_| "invalid event count")?;
    if !(1..=8).contains(&end)
        || name.is_empty()
        || !name.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err("invalid frame scope".into());
    }
    let key = format!("1\t{owner}\t{scope}\t{revision}\t{name}\t{end}");
    let mut out = format!("begin\t{key}\n");
    let mut bindings = BTreeSet::new();
    let mut events = Vec::new();
    let mut results = Vec::new();
    for line in lines {
        let (tag, body) = line.split_once('\t').ok_or("malformed record")?;
        match tag {
            "scope" => return Err("multiple frame scopes".into()),
            "binding" => {
                let (id, _) = body.split_once('\t').ok_or("malformed binding")?;
                if !bindings.insert(id) {
                    return Err("repeated binding".into());
                }
                writeln!(out, "{line}").unwrap();
            }
            "events" => events.push(body),
            _ => results.push(line),
        }
    }
    if events.len() != expected || bindings.is_empty() || results.is_empty() {
        return Err("incomplete frame source".into());
    }
    let mut cut = 0;
    let mut count = 0;
    let mut paths = BTreeMap::<u64, (usize, &str, String)>::new();
    for event in events {
        let row = event.split('\t').collect::<Vec<_>>();
        let [k, id, parent, _, before, after, _, _, _] = row[..] else {
            return Err("incomplete event projection".into());
        };
        let k = k.parse::<usize>().map_err(|_| "invalid event cut")?;
        let id = id.parse::<u64>().map_err(|_| "invalid event id")?;
        let parent = parent.parse::<u64>().map_err(|_| "invalid parent id")?;
        if k == 0 || k > end || k < cut || k > cut + 1 || id == 0 {
            return Err("event outside cut order".into());
        }
        if k != cut {
            if cut > 0 {
                writeln!(out, "seal\t{cut}\t{count}").unwrap()
            }
            writeln!(out, "cut\t{k}").unwrap();
            cut = k;
            count = 0;
        }
        // The displayed history stops at the parent. Distinct occurrences
        // with the same path stay separate via their original IDs.
        let path = if k == 1 && parent == 0 && count == 0 {
            before.to_owned()
        } else {
            let (previous, vertex, path) = paths.get(&parent).ok_or("missing event parent")?;
            if previous + 1 != k || *vertex != before {
                return Err("broken frame ancestry".into());
            }
            format!("{path},{before}")
        };
        writeln!(out, "event\t{event}\t{path}").unwrap();
        if paths.insert(id, (k, after, path)).is_some() {
            return Err("repeated event id".into());
        }
        count += 1;
    }
    if cut != end {
        return Err("incomplete horizon".into());
    }
    writeln!(out, "seal\t{cut}\t{count}\nhorizon\t{end}").unwrap();
    // Even if a coefficient concerns cut 4 it may depend on cut 8.
    // Preserve the original target cut and publish only at the horizon.
    for line in &results {
        writeln!(out, "result\t{line}").unwrap()
    }
    writeln!(
        out,
        "commit\t{key}\t{expected}\t{}\t{}",
        bindings.len(),
        results.len()
    )
    .unwrap();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOOK: &str = include_str!("../../../../AOD.ao");
    const PLAN: &str = include_str!("../../../../main/book/r01/section4.ao");

    #[test]
    fn section_four_frames_keep_the_two_arrivals_and_delay_the_law() {
        let receipt = crate::reading::run(BOOK, PLAN).unwrap();
        let feed = render(&receipt, 2, 3, 11).unwrap();
        let (front, back) = feed.split_once("horizon\t8\n").unwrap();
        assert!(front.starts_with("begin\t1\t2\t3\t11\ttransition\t8\n"));
        assert_eq!(
            front.lines().filter(|r| r.starts_with("event\t")).count(),
            681
        );
        assert_eq!(front.lines().filter(|r| r.starts_with("seal\t")).count(), 8);
        assert!(front.ends_with("seal\t8\t396\n"));
        assert!(
            front.contains("event\t4\t1674\t152\t+2\t0011\t0001\t0\t0\t0\t0000,0001,0011,0011\n")
        );
        assert!(
            front.contains("event\t4\t1678\t152\t-2\t0011\t0001\t1\t0\t0\t0000,0001,0011,0011\n")
        );
        assert!(!front.contains("result\t") && !front.contains("56/99"));
        assert!(back.contains("result\tforms\t4\t0000,0001,0011,0011\t56*x + 43*y\t"));
        assert!(
            back.contains("result\tlaws\t4\t0000,0001,0011,0011\t0001\t2\t3\t2/3\t56\t99\t56/99\n")
        );
        assert!(back.ends_with("commit\t1\t2\t3\t11\ttransition\t8\t681\t115\t637\n"));
        assert_eq!(feed, render(&receipt, 2, 3, 11).unwrap());
        for bad in [
            receipt.replace("events\t4\t1674\t152\t", "events\t4\t1674\t0\t"),
            receipt.replace("events\t4\t1678\t", "events\t4\t1674\t"),
            receipt.replace("events\t4\t1678\t", "events\t5\t1678\t"),
            receipt.replace("transition\t8\t681\n", "transition\t8\t680\n"),
        ] {
            assert!(render(&bad, 2, 3, 11).is_err());
        }
    }
}
