//! A bounded exhaustive experiment. Every continuation is a separate native
//! carrier history. No canonical branch, probability or physical arrival order.
use super::lower::Bound;
use afc_core::{LocalContrast, Q4Axis};
use ao_runtime::{
    mapped::{exclusive::Hold, Action, Fabric, Input},
    motion::{Cause, Leg, Return, State},
    relations::horizon::Alternative,
    SheddicPath,
};

#[derive(Clone, Copy, Debug)]
pub enum Policy {
    // The program grants possible routes and supplies no allocation law.
    Unbound,
    // Explicit bench realization ONLY. Enumerate every exclusive placement. One
    // compatible E2 outlet, entire positive surplus exo, no split or loss.
    ExclusiveE2 { cost: u64 },
}

#[derive(Clone, Debug)]
pub struct Link {
    pub route: usize,
    pub parent: Return,
    pub leg: Leg,
    pub pressure: u64,
    pub residual: i128,
    pub path: SheddicPath,
    pub post: State,
    pub recipient: State,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub prefixes: u64,
    pub returns: u64,
    pub retained: u64,
    pub flips: u64,
    pub unresolved: u64,
    pub incompatible: u64,
    pub outside: u64,
    pub no_surplus: u64,
    pub delivered: u64,
    pub joined: u64,
    pub lag_bound: u64,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Totals {
    pub rows: Vec<Row>,
    pub leaves: u64,
    pub received: u64,
    pub contact: u64,
    pub lag: u64,
    pub max_links: usize,
    // Histories with receipts count each target once per terminal branch.
    pub receipts: std::collections::BTreeMap<(u32, i64, i64, i64), u64>,
    pub by_recipient: std::collections::BTreeMap<u32, u64>,
}
impl Totals {
    pub fn print(&self) {
        println!("depth,prefixes,new_tips,reclosures,flips,unresolved,unsupported,outside,no_surplus,delivered,paired,lag_bound");
        for (i, r) in self.rows.iter().enumerate() {
            println!(
                "{i},{},{},{},{},{},{},{},{},{},{},{}",
                r.prefixes,
                r.returns,
                r.retained,
                r.flips,
                r.unresolved,
                r.incompatible,
                r.outside,
                r.no_surplus,
                r.delivered,
                r.joined,
                r.lag_bound
            );
        }
        for (site, count) in &self.by_recipient {
            println!("recipient={site} terminal_histories={count}");
        }
        for ((site, emit, receipt, cut), count) in &self.receipts {
            println!("recipient={site} emitted={emit} received={receipt} after_turnstile={cut} history_links={count}");
        }
        println!(
            "terminal_histories={} with_receipts={} with_pair={} with_lag={} max_links={}",
            self.leaves, self.received, self.contact, self.lag, self.max_links
        );
    }
}

pub(super) fn inputs(f: &Fabric, s: usize) -> Result<Vec<Input>, String> {
    if f.states()[s].cut == 0 {
        // No axis or sign supplied. This mounting has the uniform-open mask.
        return Ok(Q4Axis::ALL
            .into_iter()
            .flat_map(|q| [LocalContrast::Neg, LocalContrast::Pos].map(|x| Input::Edge(q, x)))
            .collect());
    }
    Ok(f.horizon(s)
        .map_err(|e| format!("continuation {e:?}"))?
        .iter()
        .map(|a| match a {
            Alternative::Edge(q, x) => Input::Edge(q, x),
            Alternative::Hinge => Input::Hinge,
            Alternative::Dwell => Input::Dwell,
        })
        .collect())
}

impl Bound<'_> {
    // Triggered only by a new live commitment. No external route ID, timer,
    // trace replay or decision from the passive reader can enter this call.
    fn follow(
        &self,
        first: Fabric,
        site: usize,
        links: Vec<Link>,
        policy: Policy,
        row: &mut Row,
        budget: &mut usize,
    ) -> Result<Vec<(Fabric, Vec<Link>)>, String> {
        let mut pending = vec![(first, site, links, 0)];
        let mut done = Vec::new();
        while let Some((f, site, links, hops)) = pending.pop() {
            if hops > self.outlets.len() {
                return Err("cycle refused".into());
            }
            let s = f.states()[site];
            let Some(tip) = s.tip.filter(|r| r.cut == s.cut) else {
                done.push((f, links));
                continue;
            };
            row.returns += 1;
            row.retained += u64::from(tip.reclosures > 0);
            row.flips += u64::from(tip.flipped);
            if let Some(c) = s.contact.filter(|c| c.outer == tip) {
                row.joined += 1;
                row.lag_bound += u64::from(c.lag.is_some());
            }
            let outlets = &self.outlets[site];
            if outlets.is_empty() {
                done.push((f, links));
                continue;
            }
            let Policy::ExclusiveE2 { cost } = policy else {
                row.unresolved += 1;
                done.push((f, links));
                continue;
            };
            // An alternative uses the entire eligible surplus exactly once.
            // Different boundaries or unimplemented partitions remain unresolved.
            if outlets.iter().any(|o| !o.direct_exo) {
                row.incompatible += 1;
                done.push((f, links));
                continue;
            }
            let out = &outlets[0];
            if outlets
                .iter()
                .any(|o| self.plan.routes[o.route].scope != self.plan.routes[out.route].scope)
            {
                row.unresolved += 1;
                done.push((f, links));
                continue;
            }
            if outlets.len() > 8 {
                return Err("outlet experiment budget exceeded".into());
            }
            for (index, out) in outlets.iter().enumerate() {
                *budget = budget.checked_sub(1).ok_or("delivery budget exceeded")?;
                let mut child = f.clone();
                let port = out.port.ok_or("unmapped outlet")?;
                // The active outlets have the same parent, scope and support.
                // No compatible budget leaves the original branch unchanged.
                let permit = match child.reserve_e2(port, tip, out.window, cost) {
                    Ok(permit) => permit,
                    Err(Hold::Unbound) => return Err("stale or invalid outlet".into()),
                    Err(reason) => {
                        if index != 0 {
                            return Err("inconsistent admission".into());
                        }
                        if reason == Hold::Outside {
                            row.outside += 1
                        } else {
                            row.no_surplus += 1
                        }
                        done.push((f, links));
                        break;
                    }
                };
                let (d, pressure, path) = permit.deliver().map_err(|e| format!("fold {e:?}"))?;
                let residual = i128::from(pressure) - i128::from(cost);
                let f = child;
                let mut links = links.clone();
                let Cause::Receipt(leg) = f.motions()[1].cause else {
                    return Err("lost receipt".into());
                };
                let post = f.states()[site];
                let recipient = f.states()[out.to];
                if leg.child != Some(tip)
                    || leg.source_terms != f.owners()[site].node().carrier.terms()
                    || leg.source_terms != d.arrival.envelope.inner_carrier.terms()
                    || leg.source_binding != s.binding
                    || leg.port != port
                    || leg.emitted != post.cut
                    || leg.received <= leg.emitted
                    || d.receipt.cut != leg.received
                    || post.binding != s.binding
                    || recipient.binding.parents == 0
                    || path.total() != residual
                    || d.arrival.envelope.cert_digest != d.receipt.cert_digest
                {
                    return Err("broken lineage".into());
                }
                row.delivered += 1;
                links.push(Link {
                    route: out.route,
                    parent: tip,
                    leg,
                    pressure,
                    residual,
                    path,
                    post,
                    recipient,
                });
                pending.push((f, out.to, links, hops + 1));
            }
        }
        Ok(done)
    }

    /// Exhaust the declared number of local decisions per prepared site.
    /// Bounds here are search limits, never transfer times or a centre clock.
    pub fn explore(
        &self,
        unprepared: Option<usize>,
        depth: usize,
        policy: Policy,
        reverse: bool,
        mut observe: impl FnMut(u64, &[Link], &Fabric),
    ) -> Result<Totals, String> {
        let (active, already) = match unprepared {
            Some(i) if self.seeds.is_empty() && i < self.initial.states().len() => (vec![i], 0),
            None if !self.seeds.is_empty() => (self.seeds.clone(), 1),
            _ => {
                return Err(
                    "use either every first contrast for one site or the declared preparations"
                        .into(),
                )
            }
        };
        if active
            .iter()
            .any(|&id| self.initial.owners()[id].node().carrier.terms() == Some([0; 3]))
        {
            return Err("cannot drive empty inventory".into());
        }
        if depth == 0
            || depth > 12
            || active.len() > 8
            || active.len() * (depth - already) > 16
            || self.initial.states().len() > 64
        {
            return Err("outside detached experiment limits".into());
        }
        let steps = active.len() * (depth - already);
        let mut total = Totals {
            rows: vec![Row::default(); steps + 1],
            ..Totals::default()
        };
        total.rows[0].prefixes = 1;
        let mut work = vec![(
            self.initial.clone(),
            vec![already; active.len()],
            Vec::<Link>::new(),
            0,
        )];
        let mut budget = 2_000_000usize;
        while let Some((f, counts, links, k)) = work.pop() {
            if k == steps {
                total.leaves += 1;
                for w in &links {
                    *total
                        .receipts
                        .entry((
                            w.leg.to.raw(),
                            w.leg.emitted,
                            w.leg.received,
                            w.recipient.cut,
                        ))
                        .or_default() += 1;
                }
                for o in f.owners().iter().filter(|o| o.received_packets() > 0) {
                    *total.by_recipient.entry(o.scope().raw()).or_default() += 1;
                }
                total.received += u64::from(!links.is_empty());
                total.contact += u64::from(f.states().iter().any(|s| s.contact.is_some()));
                total.lag += u64::from(
                    f.states()
                        .iter()
                        .any(|s| s.contact.and_then(|p| p.lag).is_some()),
                );
                total.max_links = total.max_links.max(links.len());
                observe(total.leaves, &links, &f);
                continue;
            }
            let mut alternatives = Vec::new();
            for (j, &site) in active.iter().enumerate() {
                if counts[j] < depth {
                    for input in inputs(&f, site)? {
                        alternatives.push((j, site, input));
                    }
                }
            }
            if reverse {
                alternatives.reverse()
            }
            for (j, site, input) in alternatives {
                budget = budget.checked_sub(1).ok_or("prefix budget exceeded")?;
                let mut next = f.clone();
                let mut used = counts.clone();
                let chain = links.clone();
                next.commit(Action::Local(site, input))
                    .map_err(|e| format!("local {e:?}"))?;
                used[j] += 1;
                let row = &mut total.rows[k + 1];
                row.prefixes += 1;
                for (child, history) in self.follow(next, site, chain, policy, row, &mut budget)? {
                    work.push((child, used.clone(), history, k + 1));
                }
            }
        }
        Ok(total)
    }
}
