//! A bounded, set-valued native realization. A local frontier is shared by
//! independent products. An eligible ordered contact has a separate structural
//! fold alternative. The original branch remains available. No shed permit,
//! ledger, classifier, readout or future tip is an input to an owner.
use super::{Action, CountChannel, Effect, Fabric, Input, Port, SelfOwner, State};
use crate::{
    coincident::{Direct, Hit},
    motion::{Cause, Leg},
    relations::horizon::Alternative,
};
use afc_core::{CarrierAtom, CommitKind, HalfOpenWindow, Q4Axis};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug)]
pub struct Interface {
    pub from: usize,
    pub to: usize,
    pub outer: Option<usize>,
    pub window: (i64, i64),
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub left: usize,
    pub right: usize,
    pub ltips: usize,
    pub rtips: usize,
    pub hits: usize,
    pub repeated: usize,
    pub qualified: usize,
    pub zero: usize,
    pub applied: usize,
    pub closed: usize,
    pub open: usize,
    pub qualified_closed: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub map: usize,
    pub id: usize,
    pub source: [usize; 2],
    pub axes: [Q4Axis; 2],
    pub cut: i64,
    pub direct: Option<Hit>,
    pub legs: Option<[Leg; 2]>,
    pub outer_cut: Option<i64>,
    pub vertex: u8,
    pub hinge: Option<i64>,
    pub end: Option<i64>,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Evaluation {
    pub rows: BTreeMap<(usize, i64), Row>,
    pub candidates: Vec<Candidate>,
    // Optional evidence from the two local words at each first-stage candidate.
    pub words: BTreeMap<(usize, usize), String>,
}
pub(super) struct Tip {
    pub(super) id: usize,
    pub(super) state: State,
    pub(super) owner: Box<SelfOwner>,
}
struct Node {
    state: State,
    fresh: Option<Tip>,
    children: Vec<usize>,
}
struct Tree {
    nodes: Vec<Node>,
    counts: Vec<(usize, usize)>,
}

fn grow(tree: &mut Tree, branch: &Fabric, site: usize, limit: usize) -> Result<usize, String> {
    let state = branch.states[site];
    let cut = state.cut as usize;
    let id = tree.nodes.len();
    let fresh = state.tip.filter(|t| t.cut == state.cut).map(|_| Tip {
        id,
        state,
        owner: Box::new(branch.owners[site]),
    });
    tree.counts[cut].0 += 1;
    tree.counts[cut].1 += usize::from(fresh.is_some());
    tree.nodes.push(Node {
        state,
        fresh,
        children: Vec::new(),
    });
    if cut < limit {
        let h = branch.horizon(site).map_err(|e| format!("horizon {e:?}"))?;
        for next in h.iter() {
            let input = match next {
                Alternative::Edge(a, s) => Input::Edge(a, s),
                Alternative::Hinge => Input::Hinge,
                Alternative::Dwell => Input::Dwell,
            };
            let mut child = branch.clone();
            child
                .commit(Action::Local(site, input))
                .map_err(|e| format!("native cut {e:?}"))?;
            let i = grow(tree, &child, site, limit)?;
            tree.nodes[id].children.push(i);
        }
    }
    Ok(id)
}
fn word(t: &Tip) -> String {
    // Native dwell bursts are compacted. Decode only to display evidence.
    let mut a = Vec::new();
    for e in t.owner.trace().as_slice() {
        if e.kind == CommitKind::EdgeStep {
            a.extend(std::iter::repeat_n(
                "D".to_string(),
                e.dwell_burst_len as usize,
            ));
        }
        match e.kind {
            CommitKind::EdgeStep => {
                if let (CarrierAtom::Contrast(sign), Some(axis)) = (e.atom, e.incoming.axis()) {
                    a.push(format!("{:+}", (axis.index() as i8 + 1) * sign.sign_i8()));
                }
            }
            CommitKind::HingeEntry => a.push("H".to_string()),
            CommitKind::DwellStep => a.extend(std::iter::repeat_n(
                "D".to_string(),
                e.dwell_burst_len as usize,
            )),
            _ => {}
        }
    }
    a.join("/")
}

pub(super) struct Run<'a> {
    template: &'a Fabric,
    result: Evaluation,
    proofs: BTreeMap<usize, Vec<Tip>>,
    evidence: bool,
    budget: usize,
    candidate_limit: usize,
}
impl<'a> Run<'a> {
    pub(super) fn new(template: &'a Fabric, evidence: bool) -> Self {
        Self {
            template,
            result: Evaluation::default(),
            proofs: BTreeMap::new(),
            evidence,
            budget: 12_000_000,
            candidate_limit: 30_000,
        }
    }

    // The timing quotient has a finite, exactly known number of axis pairs.
    // Reserve that separately from the exhaustive product and its proof budget.
    pub(super) fn reserve_representatives(&mut self, count: usize) -> Result<(), String> {
        self.result
            .candidates
            .try_reserve_exact(count)
            .map_err(|_| "structural branch capacity")?;
        self.candidate_limit = count;
        Ok(())
    }

    // Standalone representative branch. Drop the proof after publishing
    // the result. Only the full product is allowed to reuse it at depth 2.
    pub(super) fn branch(&mut self, m: Interface, arms: [&Tip; 2], hit: Hit) -> Result<(), String> {
        if arms[0].state.tip != Some(hit.a)
            || arms[1].state.tip != Some(hit.b)
            || arms.map(|a| a.state.binding) != hit.bindings
        {
            return Err("representative lacks the original contacts".into());
        }
        self.candidate(0, m, arms, Some(hit))?;
        self.proofs.clear();
        Ok(())
    }

    pub(super) fn finish(self) -> Evaluation {
        self.result
    }

    fn product(
        &mut self,
        r: usize,
        m: Interface,
        trees: [&Tree; 2],
        indices: [usize; 2],
        mut c: Direct,
        prior: bool,
    ) -> Result<(), String> {
        self.budget = self
            .budget
            .checked_sub(1)
            .ok_or("product budget exceeded")?;
        let [a, b] = std::array::from_fn(|i| &trees[i].nodes[indices[i]]);
        let applied = c.applied;
        let event = c.advance(&a.state, &b.state)?;
        if c.applied != applied {
            self.result
                .rows
                .entry((r, a.state.cut))
                .or_default()
                .applied += 1;
        }
        if let Some(hit) = event {
            let row = self.result.rows.entry((r, a.state.cut)).or_default();
            row.hits += 1;
            row.repeated += usize::from(prior);
            row.qualified += usize::from(hit.lag.is_some());
            row.zero += usize::from(hit.lag == Some(0));
            let arms = [
                a.fresh.as_ref().ok_or("no left proof")?,
                b.fresh.as_ref().ok_or("no right proof")?,
            ];
            self.candidate(r, m, arms, Some(hit))?;
        }
        for &i in &a.children {
            for &j in &b.children {
                self.product(r, m, trees, [i, j], c.clone(), prior || event.is_some())?;
            }
        }
        Ok(())
    }
    // Structural Fold↑ is a candidate on each eligible pair, never an
    // emission. The operand order is the declared ordered incidence. A
    // receiver can remain open even though both children are certified.
    fn candidate(
        &mut self,
        r: usize,
        m: Interface,
        arms: [&Tip; 2],
        direct: Option<Hit>,
    ) -> Result<(), String> {
        if self.result.candidates.len() >= self.candidate_limit {
            return Err("structural branch capacity".into());
        }
        let [a, b] = arms;
        let cut = a.state.cut;
        let axes = [
            a.state.incoming.axis().ok_or("missing left axis")?,
            b.state.incoming.axis().ok_or("missing right axis")?,
        ];
        let id = self.result.candidates.len();
        let mut record = Candidate {
            map: r,
            id,
            source: [a.id, b.id],
            axes,
            cut,
            direct,
            legs: None,
            outer_cut: None,
            vertex: 0,
            hinge: None,
            end: None,
        };
        let sites = [m.from, m.to];
        if self.evidence && direct.is_some() {
            for (site, t) in sites.into_iter().zip(arms) {
                self.result
                    .words
                    .entry((site, t.id))
                    .or_insert_with(|| word(t));
            }
        }
        if let Some(dest) = m.outer {
            // Branch-local native snapshots. No events or proposals are
            // reconstructed from a summary, digest, or comparator result.
            let mut fork = self.template.clone();
            for (i, src) in sites.into_iter().enumerate() {
                let t = arms[i];
                if t.state.cut != cut
                    || !t.state.tip.is_some_and(|v| v.cut == cut)
                    || t.owner.node().carrier.binding() != t.state.binding
                    || t.state.scope != fork.sites[src].scope
                    || t.state.anchor == fork.sites[dest].anchor
                    || fork.sites[dest].boundary.adm_e4[axes[i].index()] & 1 == 0
                {
                    return Err("invalid structural operands".into());
                }
                fork.owners[src] = *t.owner;
                fork.states[src] = t.state;
            }
            // Use stable distinct port identifiers even in a nested proof.
            let p = 2 * r;
            fork.ports.resize(
                p + 2,
                Port {
                    from: 0,
                    to: 0,
                    axis: None,
                    open: false,
                },
            );
            for i in 0..2 {
                fork.ports[p + i] = Port {
                    from: sites[i],
                    to: dest,
                    axis: Some(axes[i]),
                    open: true,
                };
            }
            let width =
                u32::try_from(m.window.1 - m.window.0).map_err(|_| "invalid contact width")?;
            fork.states[dest].channel = Some(CountChannel {
                ports: [p, p + 1],
                width,
                weight: 3,
            });
            fork.states[dest].current = Some(0);
            let mut legs = Vec::with_capacity(2);
            for i in 0..2 {
                let Effect::Delivered(d) = fork
                    .commit(Action::Forward(p + i))
                    .map_err(|e| format!("structural fold {e:?}"))?
                else {
                    return Err("missing receipt".into());
                };
                let Cause::Receipt(l) = fork.motions()[1].cause else {
                    return Err("missing source".into());
                };
                if l.child != arms[i].state.tip
                    || l.source_binding != arms[i].state.binding
                    || l.source_terms != arms[i].owner.node().carrier.terms()
                    || d.arrival.envelope.inner_carrier != arms[i].owner.node().carrier
                    || l.emitted != cut + 1
                    || l.received <= l.emitted
                    || !d.arrival.envelope.verify_integrity()
                    || d.receipt.cert_digest != d.arrival.envelope.cert_digest
                {
                    return Err("broken structural lineage".into());
                }
                for x in d.local.iter().flatten() {
                    if x.kind == CommitKind::HingeEntry {
                        record.hinge = Some(x.cut);
                    }
                }
                legs.push(l);
            }
            let legs = [legs[0], legs[1]];
            let target = fork.states[dest];
            record.legs = Some(legs);
            record.vertex = target.vertex.bits();
            record.end = Some(target.cut);
            let row = self.result.rows.entry((r, cut)).or_default();
            if let Some(contact) = target.contact {
                if contact.legs != legs
                    || target.tip != Some(contact.outer)
                    || contact.outer.cut != target.cut
                    || contact.outer.first <= cut
                    || record.hinge != Some(contact.outer.hinge)
                    || contact.outer.scope != target.scope
                    || contact.lag.is_some()
                {
                    return Err("unrelated outer return".into());
                }
                record.outer_cut = Some(target.cut);
                row.closed += 1;
                row.qualified_closed += usize::from(direct.is_some_and(|h| h.lag.is_some()));
                self.proofs.entry(dest).or_default().push(Tip {
                    id,
                    state: target,
                    owner: Box::new(fork.owners[dest]),
                });
            } else {
                row.open += 1;
            }
        }
        self.result.candidates.push(record);
        Ok(())
    }
}

impl Fabric {
    /// Simultaneous common local cuts, neutral count comparator. Direct
    /// contacts are independent of proposals to construct an outer owner.
    /// Ordered binary lifts form a forest, with no double use in a branch.
    pub fn relational(&self, maps: &[Interface], evidence: bool) -> Result<Evaluation, String> {
        if !self.ports.is_empty() || self.states.len() > 16 || maps.len() > 16 {
            return Err("expected bounded structural mount".into());
        }
        let mut used = BTreeSet::new();
        let mut produced = BTreeSet::new();
        let mut run = Run::new(self, evidence);
        for (r, &m) in maps.iter().enumerate() {
            let w = HalfOpenWindow::new(m.window.0, m.window.1).ok_or("window")?;
            if m.window.0 < 0 || m.window.1 > i64::from(u32::MAX) {
                return Err("comparison bounds".into());
            }
            let [a, b] = [m.from, m.to];
            if a >= self.states.len()
                || b >= self.states.len()
                || a == b
                || self.sites[a].anchor != self.sites[b].anchor
                || !used.insert(a)
                || !used.insert(b)
            {
                return Err("non-disjoint or unmapped structural comparison".into());
            }
            let nested = produced.contains(&a) && produced.contains(&b);
            if let Some(dest) = m.outer {
                if dest >= self.states.len()
                    || self.states[dest].cut != 0
                    || used.contains(&dest)
                    || self.sites[dest].anchor == self.sites[a].anchor
                    || !produced.insert(dest)
                {
                    return Err("invalid outer destination".into());
                }
            }
            if nested {
                // Inputs here are independent earlier structural alternatives.
                // No ancestor's bip becomes a new outer bip.
                let left = run.proofs.remove(&a).unwrap_or_default();
                let right = run.proofs.remove(&b).unwrap_or_default();
                for x in &left {
                    for y in &right {
                        run.budget = run
                            .budget
                            .checked_sub(1)
                            .ok_or("nested product budget exceeded")?;
                        if x.state.cut != y.state.cut
                            || ![x, y].iter().all(|t| {
                                t.state.tip.is_some_and(|v| {
                                    w.contains(v.first) && w.contains(v.cut) && v.cut == t.state.cut
                                })
                            })
                        {
                            continue;
                        }
                        let row = run.result.rows.entry((r, x.state.cut)).or_default();
                        row.hits += 1;
                        run.candidate(r, m, [x, y], None)?;
                    }
                }
            } else {
                if m.window.1 > 6
                    || [a, b]
                        .iter()
                        .any(|&s| self.states[s].cut != 1 || self.states[s].tip.is_some())
                {
                    return Err(
                        "leaf comparison requires two seed edges and at most six cuts".into(),
                    );
                }
                let depth = m.window.1 as usize;
                let mut trees: [Tree; 2] = std::array::from_fn(|_| Tree {
                    nodes: Vec::new(),
                    counts: vec![(0, 0); depth + 1],
                });
                for (t, site) in trees.iter_mut().zip([a, b]) {
                    grow(t, self, site, depth)?;
                }
                for k in 1..=depth {
                    let [(left, ltips), (right, rtips)] = trees.each_ref().map(|t| t.counts[k]);
                    run.result.rows.insert(
                        (r, k as i64),
                        Row {
                            left,
                            right,
                            ltips,
                            rtips,
                            ..Row::default()
                        },
                    );
                }
                run.product(
                    r,
                    m,
                    trees.each_ref(),
                    [0, 0],
                    Direct::new(m.window, 3)?,
                    false,
                )?;
            }
        }
        Ok(run.result)
    }
}
