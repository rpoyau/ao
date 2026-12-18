//! Read an explicit binary, ordered, cross-coordinate construction. Each
//! declaration occurrence binds one site and one lineage. A leaf return says
//! nothing about whether its proposed support or physical label was realized.
//! References are indices within ONE returned book. No API imports old proofs.
use crate::tracker::{TrackError, Tracker};
use afc_core::{CommitEvent, CommitKind, OctalAnchor, Q4Axis, ScopeId};
use ao_runtime::mapped::{Action, Delivery, Effect, Fabric, Port, Refusal, Site};
use ao_tiny::topology::{Fractal, Node, NodeId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    Unbound,
    ArchiveCapacity,
    InvalidReceipt,
    Stream(TrackError),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub lineage: u32,
    /// Ordered port IDs for this binary construction. None for leaves.
    pub via: Option<[usize; 2]>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leg {
    pub child: usize,
    pub port: usize,
    pub axis: Q4Axis,
    pub fold: CommitEvent,
    pub receipt: CommitEvent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proof {
    /// Same occurrence only. No scalar or digest serves as a proof reference.
    pub prior: Option<usize>,
    pub reclosures: u64,
    pub orientation: i8,
    pub flipped: bool,

    pub occurrence: usize,
    pub root: NodeId,
    pub lineage: u32,
    pub cut: i64,
    pub events: [CommitEvent; 3],
    pub inputs: Option<[Leg; 2]>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldRead {
    pub source: usize,
    pub port: usize,
    pub emit: i64,
    pub receive: i64,
    pub digest: u64,
    pub child: Option<usize>,
    pub returns: u64,
    pub bips: u64,
}
#[derive(Debug)]
pub struct Book {
    pub folds: Vec<FoldRead>,
    pub tips: Vec<Option<usize>>,

    pub cursors: Vec<Tracker>,
    /// Optional retained history costs space per witness. It is never traversed
    /// by the update. The two indices on a proof expose one level directly.
    pub proofs: Vec<Proof>,
}
#[derive(Default)]
struct State {
    ready: Option<usize>,
    pending: Option<Leg>,
    tail: [Option<CommitEvent>; 2],
}
struct Reader<'a> {
    plan: &'a Fractal,
    binds: &'a [Binding],
    ports: &'a [Port],
    states: Vec<State>,
    book: Book,
}
impl<'a> Reader<'a> {
    fn bind(
        plan: &'a Fractal,
        binds: &'a [Binding],
        sites: &[Site],
        ports: &'a [Port],
        capacity: usize,
    ) -> Result<Self, ReadError> {
        use ReadError::Unbound;
        if plan.declarations.len() != sites.len() || binds.len() != sites.len() {
            return Err(Unbound);
        }
        let mut cursors = Vec::new();
        let mut coords = std::collections::BTreeMap::new();
        let mut coord = Vec::new();
        let mut occurrences = std::collections::BTreeSet::new();
        for (i, (name, _, root)) in plan.declarations.iter().enumerate() {
            let next = coords.len();
            coord.push(*coords.entry(name).or_insert(next));
            // An alias to the same graph node erases which occurrence
            // Inner meant. Equal shapes with separate roots remain distinct.
            if !occurrences.insert((coord[i], *root)) {
                return Err(Unbound);
            }
            let b = binds[i];
            if (sites[i].scope, sites[i].anchor) != (b.scope, b.anchor) {
                return Err(Unbound);
            }
            match (plan.nodes.get(*root), b.via) {
                (Some(Node::Support { .. } | Node::Counts { .. } | Node::Input), None) => {}
                (Some(Node::Fusion { inputs }), Some(pair))
                    if inputs.len() == 2 && pair[0] != pair[1] =>
                {
                    for (j, port) in pair.into_iter().enumerate() {
                        let p = ports.get(port).ok_or(Unbound)?;
                        let Some(Node::Inner {
                            source,
                            target,
                            root,
                        }) = plan.nodes.get(inputs[j])
                        else {
                            return Err(Unbound);
                        };
                        if p.from >= i
                            || p.to != i
                            || *root != plan.declarations[p.from].2
                            || *source != coord[p.from]
                            || *target != coord[i]
                        {
                            return Err(Unbound);
                        }
                    }
                }
                _ => return Err(Unbound),
            }
            cursors.push(Tracker::new(b.scope, b.anchor, b.lineage));
        }
        // No action creates more than one proof. Archive allocation is
        // outside the measured read, with a fallible up-front limit.
        let mut proofs = Vec::new();
        proofs
            .try_reserve_exact(capacity)
            .map_err(|_| ReadError::ArchiveCapacity)?;
        let mut folds = Vec::new();
        folds
            .try_reserve_exact(capacity)
            .map_err(|_| ReadError::ArchiveCapacity)?;
        Ok(Self {
            plan,
            binds,
            ports,
            states: (0..sites.len()).map(|_| State::default()).collect(),
            book: Book {
                cursors,
                proofs,
                folds,
                tips: vec![None; sites.len()],
            },
        })
    }
    fn read(&mut self, i: usize, e: CommitEvent) -> Result<bool, ReadError> {
        Ok(self.book.cursors[i]
            .observe(&e, self.binds[i].lineage)
            .map_err(ReadError::Stream)?
            .is_some())
    }
    fn record(&mut self, i: usize, events: [CommitEvent; 3], inputs: Option<[Leg; 2]>) {
        // Local witnesses need a true hinge immediately after the first
        // edge. Raw dwell is trace-free. A joined witness instead has an
        // explicitly checked receipt between its two branches.
        if inputs.is_none() && events[0].cut.checked_add(1) != Some(events[1].cut) {
            return;
        }
        if let Some(prior) = self.book.tips[i] {
            if self.book.proofs[prior].events[0].prev_vertex != events[0].prev_vertex {
                return;
            }
        }
        // Only accepted evidence can make a proof index available to a fold.
        self.states[i].ready = Some(self.book.proofs.len());
        let prior = self.book.tips[i].replace(self.book.proofs.len());
        let orientation = match events[0].atom {
            afc_core::CarrierAtom::Contrast(c) => c.sign_i8(),
            _ => unreachable!("certified return starts on an edge"),
        };
        let flipped = prior.is_some_and(|id| self.book.proofs[id].orientation != orientation);
        let reclosures = prior.map_or(0, |id| self.book.proofs[id].reclosures + 1);
        self.book.proofs.push(Proof {
            prior,
            reclosures,
            orientation,
            flipped,
            occurrence: i,
            root: self.plan.declarations[i].2,
            lineage: self.binds[i].lineage,
            cut: events[2].cut,
            events,
            inputs,
        });
    }
    fn deliver(&mut self, d: &Delivery) -> Result<(), ReadError> {
        let p = self.ports[d.port];
        let (a, b) = (p.from, p.to);
        let arr = d.arrival;
        let env = arr.envelope;
        if !env.verify_integrity()
            || Some(arr.axis) != p.axis
            || (arr.from_scope, arr.to_scope) != (self.binds[a].scope, self.binds[b].scope)
            || (env.scope, env.anchor) != (self.binds[a].scope, self.binds[a].anchor)
            || d.fold.kind != CommitKind::FoldUp
            || d.receipt.kind != CommitKind::BetweenRecv
            || d.fold.cut != env.fold_cut
            || d.receipt.cut <= env.fold_cut
            || d.fold.cert_digest != env.cert_digest
            || d.receipt.cert_digest != env.cert_digest
        {
            return Err(ReadError::InvalidReceipt);
        }
        self.read(a, d.fold)?;
        self.read(b, d.receipt)?;
        // Transport is already complete. Consume at most one immediately preceding
        // return. A repeated fold or unrelated older start cannot supply this leg.
        let leg = self.states[a]
            .ready
            .take()
            .filter(|&r| {
                let proof = &self.book.proofs[r];
                proof.occurrence == a
                    && proof.cut.checked_add(1) == Some(env.fold_cut)
                    && proof.events[2].vertex == env.end_vertex
            })
            .map(|child| Leg {
                child,
                port: d.port,
                axis: arr.axis,
                fold: d.fold,
                receipt: d.receipt,
            });
        let stream = &self.book.cursors[a];
        self.book.folds.push(FoldRead {
            source: a,
            port: d.port,
            emit: d.fold.cut,
            receive: d.receipt.cut,
            digest: d.fold.cert_digest,
            child: leg.map(|l| l.child),
            returns: stream.returns,
            bips: stream.bips,
        });
        self.states[a].pending = None;
        self.states[a].tail = [None, None];
        let previous = std::mem::take(&mut self.states[b]);
        let mut returned = false;
        for e in d.local.iter().flatten() {
            returned = self.read(b, *e)?;
        }
        if let (Some(pair), Some(leg)) = (self.binds[b].via, leg) {
            match d.local {
                [Some(edge), None]
                    if pair[0] == d.port && edge.incoming.axis() == Some(arr.axis) =>
                {
                    self.states[b].pending = Some(leg);
                    self.states[b].tail[0] = Some(edge);
                }
                [Some(hinge), Some(edge)]
                    if pair[1] == d.port && returned && edge.incoming.axis() == Some(arr.axis) =>
                {
                    if let (Some(first), Some(start)) = (previous.pending, previous.tail[0]) {
                        if first.port == pair[0]
                            && first.child != leg.child
                            && start.cut < d.receipt.cut
                            && crate::closure::certify_three(&start, &hinge, &edge).is_some()
                        {
                            self.record(b, [start, hinge, edge], Some([first, leg]));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn accept(&mut self, action: Action, effect: &Effect) -> Result<(), ReadError> {
        match (action, effect) {
            (Action::Forward(_), Effect::Delivered(d)) => self.deliver(d)?,
            // Working-buffer rollover has no physical cut. Retain the two
            // committed predecessors and any pending ordered incidence.
            (Action::Rollover(_), Effect::Rolled) => {}
            (Action::Local(i, _), Effect::Local(local)) => {
                self.states[i].ready = None;
                self.states[i].pending = None;
                if let Some(e) = *local {
                    let returned = self.read(i, e)?;
                    let [x, y] = self.states[i].tail;
                    self.states[i].tail = [y, Some(e)];
                    if let (true, None, Some(first), Some(second)) =
                        (returned, self.binds[i].via, x, y)
                    {
                        if crate::closure::certify_three(&first, &second, &e).is_some() {
                            self.record(i, [first, second, e], None);
                        }
                    }
                }
            }
            _ => return Err(ReadError::InvalidReceipt),
        }
        Ok(())
    }
}
pub struct Run {
    pub fabric: Fabric,
    pub observation: Option<Result<Book, ReadError>>,
}
/// The same input sequence is consumed even after a reader error. The sink sees
/// an immutable result after each action. Only the caller supplies input.
pub fn execute(
    sites: &[Site],
    ports: &[Port],
    actions: &[Action],
    proposal: Option<(&Fractal, &[Binding])>,
    mut sink: impl FnMut(&Result<Effect, Refusal>),
) -> Result<Run, Refusal> {
    let mut fabric = Fabric::new(sites, ports)?;
    let mut observer = proposal.map(|(p, b)| Reader::bind(p, b, sites, ports, actions.len()));
    for &action in actions {
        let effect = fabric.commit(action);
        if let (Some(Ok(reader)), Ok(out)) = (&mut observer, &effect) {
            if let Err(e) = reader.accept(action, out) {
                observer = Some(Err(e))
            }
        }
        sink(&effect);
    }
    Ok(Run {
        fabric,
        observation: observer.map(|r| r.map(|s| s.book)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use afc_core::BoundaryAdmissibility;
    #[test]
    fn reject_unresolved_same_coordinate_aliases() {
        let p = ao_tiny::topology::compile_fractal(
            "0|- x = 1:2:6\n0|- y = x\n0|- b = 1:2:6\n1|- z = x ++ b\n",
        )
        .unwrap();
        let sites = [1, 2, 3, 4].map(|n| Site {
            scope: ScopeId::new(n),
            anchor: OctalAnchor::new(n as u64),
            boundary: BoundaryAdmissibility::UNIFORM_OPEN,
        });
        let mut binds = sites.map(|s| Binding {
            scope: s.scope,
            anchor: s.anchor,
            lineage: 1,
            via: None,
        });
        binds[3].via = Some([0, 1]);
        let ports = [1, 2].map(|from| Port {
            from,
            to: 3,
            axis: Some(Q4Axis::E1),
            open: true,
        });
        let r = execute(
            &sites,
            &ports,
            &[Action::Forward(0), Action::Forward(1)],
            Some((&p, &binds)),
            |_| {},
        )
        .unwrap();
        assert!(matches!(r.observation, Some(Err(ReadError::Unbound))));
        assert_eq!(r.fabric.owners()[3].received_packets(), 2);
    }
}
