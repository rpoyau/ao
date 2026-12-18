//! Passive export of the existing conditional E2 experiment. One source,
//! one local decision prefix per alternative. Only a terminal emission can
//! be exported. Otherwise one receipt could recur in many descendant leaves.
//! Branch IDs belong to this experiment and never identify §4 occurrences.
use super::{
    frontier::{Link, Policy},
    lower::Bound,
    manuscript::token,
};
use afc_core::{CarrierAtom, CommitEvent, CommitKind};
use ao_runtime::mapped::{Fabric, Input};
use ao_tiny::wiring;

// Only a local sender before its first fold has a contiguous local clock.
// Additional dwells are certified on the next contrast, never guessed from
// a gap in the trace or an equal pair of vertices.
fn prefix(events: &[CommitEvent], depth: usize) -> Result<String, String> {
    let mut tokens = Vec::new();
    for e in events {
        let n = e.dwell_burst_len as usize;
        if e.cut != (tokens.len() + n + 1) as i64 || e.cut > depth as i64 {
            return Err("incomplete local prefix".into());
        }
        let step = match (e.kind, e.atom) {
            (CommitKind::EdgeStep, CarrierAtom::Contrast(sign)) => {
                tokens.extend((0..n).map(|_| token(Input::Dwell)));
                Input::Edge(e.incoming.axis().ok_or("axis missing")?, sign)
            }
            (CommitKind::HingeEntry, CarrierAtom::HINGE) if n == 0 => Input::Hinge,
            _ => return Err("nonlocal prefix".into()),
        };
        tokens.push(token(step));
    }
    if tokens.len() != depth {
        return Err("truncated sender".into());
    }
    Ok(tokens.join(","))
}

fn receipt(
    bound: &Bound<'_>,
    depth: usize,
    policy: Policy,
    branch: u64,
    link: &Link,
    f: &Fabric,
) -> Result<String, String> {
    let Policy::ExclusiveE2 { cost } = policy else {
        return Err("unbound emission".into());
    };
    let route = &bound.plan.routes[link.route];
    let (src, dst) = (bound.owners[route.from], bound.owners[route.to]);
    let (_, lo, hi) = bound.plan.windows[&route.scope];
    let (parent, leg) = (link.parent, link.leg);
    let (fold, local) = f.owners()[src]
        .trace()
        .as_slice()
        .split_last()
        .ok_or("missing fold")?;
    let recv = f.owners()[dst]
        .trace()
        .as_slice()
        .first()
        .ok_or("missing receipt")?;
    if parent.cut != depth as i64
        || link.post != f.states()[src]
        || link.recipient != f.states()[dst]
        || f.owners()[dst].received_packets() != 1
    {
        return Err("only terminal, single-hop receipts can be exported".into());
    }
    if route.kind != "exo"
        || route.support != "E2"
        || route.axis != leg.axis.index() + 1
        || !bound.outlets[src]
            .iter()
            .any(|o| o.route == link.route && o.port == Some(leg.port))
        || (parent.scope, parent.anchor) != (link.post.scope, link.post.anchor)
        || leg.child != Some(parent)
        || leg.from != parent.scope
        || leg.to != link.recipient.scope
        || leg.source_binding != link.post.binding
        || link.recipient.binding.parents == 0
        || !(lo < parent.first && parent.first < parent.hinge && parent.hinge < parent.cut)
        || leg.emitted != parent.cut + 1
        || leg.emitted > hi
        || leg.received <= leg.emitted
        || (fold.kind, fold.cut, fold.scope, fold.vertex)
            != (CommitKind::FoldUp, leg.emitted, leg.from, link.post.vertex)
        || link.post.cut != leg.emitted
        || (recv.kind, recv.cut, recv.scope, recv.cert_digest)
            != (
                CommitKind::BetweenRecv,
                leg.received,
                leg.to,
                fold.cert_digest,
            )
        || link.path.x_exo <= 0
        || link.path.x_exo != link.residual
        || link.residual != i128::from(link.pressure) - i128::from(cost)
    {
        return Err("broken delivery witness".into());
    }
    let tokens = prefix(local, depth)?;
    Ok(format!(
        "receipt\t{branch}\t{}\t{}\t{}\t{}\t{}/{}\t{}\t{}\t{}\t{}\t{:04b}\t{:04b}\t{}\t{}\t{}\t{tokens}\t{:016x}\n",
        parent.first, parent.cut, leg.emitted, leg.received, route.kind, route.support,
        leg.to.raw(), link.pressure, link.path.x_exo, link.post.cut, link.post.vertex.bits(),
        link.recipient.vertex.bits(), route.scope, leg.from.raw(), parent.hinge, fold.cert_digest
    ))
}

fn capture(source: &str, site: &str, depth: usize, cost: &str) -> Result<String, String> {
    let plan = wiring::compile(source)?;
    let b = Bound::mount(&plan)?;
    let target = match site {
        "seeds" if b.seeds.len() == 1 => None,
        "seeds" => return Err("delivery requires exactly one prepared sender".into()),
        name => Some(b.site(name)?),
    };
    let policy = match cost {
        "unbound" => Policy::Unbound,
        s if s.bytes().all(|c| c.is_ascii_digit()) && (s == "0" || !s.starts_with('0')) => {
            Policy::ExclusiveE2 {
                cost: s.parse().map_err(|_| "invalid closure cost")?,
            }
        }
        _ => return Err("expected a decimal cost or unbound".into()),
    };
    let mut rows = String::new();
    let mut count = 0;
    let mut error = None;
    // Validate the entire frontier before writing even the first row.
    let t = b.explore(target, depth, policy, false, |id, links, f| {
        if error.is_some() {
            return;
        }
        let result = match links {
            [] => return,
            [one] => receipt(&b, depth, policy, id, one, f),
            _ => Err("multiple transfers in one terminal branch".into()),
        };
        match result {
            Ok(row) => {
                rows.push_str(&row);
                count += 1;
            }
            Err(e) => error = Some(e),
        }
    })?;
    if let Some(e) = error {
        return Err(e);
    }
    if count != t.received || count != t.rows.iter().map(|r| r.delivered).sum::<u64>() {
        return Err("receipt count disagrees with delivery frontier".into());
    }
    Ok(format!(
        "bench\t{cost}\t{depth}\t{}\t{count}\n{rows}",
        t.leaves
    ))
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let [file, site, depth, cost] = args else {
        return Err("usage: ao delivery FILE SITE|seeds DEPTH COST|unbound".into());
    };
    let depth = depth.parse().map_err(|_| "invalid depth")?;
    let source = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    print!("{}", capture(&source, site, depth, cost)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const PORT: &str = include_str!("../../../main/book/r04/port.ao");

    #[test]
    fn conditional_route_requires_commitment_and_positive_budget() {
        let result = capture(PORT, "seeds", 3, "6").unwrap();
        assert_eq!(result, capture(PORT, "seeds", 3, "6").unwrap());
        let mut lines = result.lines();
        assert_eq!(lines.next(), Some("bench\t6\t3\t21\t1"));
        let row: Vec<_> = lines.next().unwrap().split('\t').collect();
        assert_eq!(row.len(), 18);
        assert_eq!(
            &row[..17],
            &[
                "receipt",
                "9",
                "1",
                "3",
                "4",
                "5",
                "exo/E2",
                "2",
                "9",
                "3",
                "4",
                "0000",
                "0001",
                "I",
                "1",
                "2",
                "+1,0_H,-1"
            ]
        );
        assert_eq!(row[17].len(), 16);
        assert!(u64::from_str_radix(row[17], 16).is_ok());
        assert!(lines.next().is_none());
        for cost in ["unbound", "9", "10"] {
            assert_eq!(
                capture(PORT, "seeds", 3, cost).unwrap(),
                format!("bench\t{cost}\t3\t21\t0\n")
            );
        }
        let closed = PORT.replace("(0,6]", "(0,3]");
        assert_eq!(
            capture(&closed, "seeds", 3, "6").unwrap(),
            "bench\t6\t3\t21\t0\n"
        );
    }

    #[test]
    fn export_rejects_recounting_and_invalid_preparation() {
        assert!(capture(PORT, "seeds", 4, "6").is_err());
        assert!(capture(PORT, "seeds", 0, "6").is_err());
        assert!(capture(PORT, "seeds", 3, "-1").is_err());
        assert!(capture(PORT, "seeds", 3, "06").is_err());
        assert!(capture(PORT, "/wave/current", 3, "6").is_err());
    }

    #[test]
    fn terminal_emission_keeps_the_recorded_dwell_burst() {
        let result = capture(PORT, "seeds", 5, "12").unwrap();
        let mut lines = result.lines();
        assert_eq!(lines.next(), Some("bench\t12\t5\t521\t1"));
        let row: Vec<_> = lines.next().unwrap().split('\t').collect();
        assert_eq!(&row[2..6], &["1", "5", "6", "7"]);
        assert_eq!(&row[8..11], &["15", "3", "6"]);
        assert_eq!(row[16], "+1,0_H,0_D,0_D,-1");
    }

    #[test]
    fn unprepared_site_preserves_exclusive_outlet_alternatives() {
        let source = include_str!("../../../ao/fixtures/binding/slit.ao");
        let result = capture(source, "/incident/current", 3, "6").unwrap();
        let mut lines = result.lines();
        assert_eq!(lines.next(), Some("bench\t6\t3\t176\t16"));
        let rows: Vec<_> = lines.map(|s| s.split('\t').collect::<Vec<_>>()).collect();
        for site in ["2", "3"] {
            assert_eq!(rows.iter().filter(|row| row[7] == site).count(), 8);
        }
        assert_eq!(
            rows.iter()
                .map(|row| row[1])
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            16
        );
    }
}
