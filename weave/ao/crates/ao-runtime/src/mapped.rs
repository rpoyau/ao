//! Explicit, bounded transport for a supplied port graph. The owner receiving
//! a packet is also the owner that steps its turnstile. No motif, return, RD,
//! readout, shape or inference enters this API.
pub mod exclusive;
pub mod relational;
pub mod timing;
use crate::motion::{Cause, CountChannel, Leg, Motion, State};
use afc_core::{
    BetweenChannel, BoundaryAdmissibility, CommitEvent, DwellZero, HingeZero, LocalContrast,
    OctalAnchor, Q4Axis, ScopeId, SelfOwner, StepOutcome, TurnstileEvent, MAX_CARRIER_LEN,
    MAX_TRACE_EVENTS,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub boundary: BoundaryAdmissibility,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    pub from: usize,
    pub to: usize,
    pub axis: Option<Q4Axis>,
    pub open: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Edge(Q4Axis, LocalContrast),
    Hinge,
    Dwell,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Local(usize, Input),
    Forward(usize),
    Rollover(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    BadAddress,
    Unmapped,
    InvalidEnvelope,
    Closed,
    Capacity,
}
/// Direct evidence copied after commitment. The local records belong to the
/// receiving owner. A blocked turnstile can have a real receipt and no steps.
#[derive(Debug, PartialEq, Eq)]
pub struct Delivery {
    pub port: usize,
    pub arrival: TurnstileEvent,
    pub fold: CommitEvent,
    pub receipt: CommitEvent,
    pub local: [Option<CommitEvent>; 2],
}
#[derive(Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Effect {
    Local(Option<CommitEvent>),
    Delivered(Delivery),
    Rolled,
}

#[derive(Clone)]
pub struct Fabric {
    owners: Vec<SelfOwner>,
    local_domain: Option<u16>,
    sites: Vec<Site>,
    ports: Vec<Port>,
    states: Vec<State>,
    // At most one fold, one receipt, one hinge and one edge per action.
    latest: Vec<Motion>,
}

impl Fabric {
    pub fn new(sites: &[Site], ports: &[Port]) -> Result<Self, Refusal> {
        let mut scopes = BTreeSet::new();
        if sites.iter().any(|s| !scopes.insert(s.scope))
            || ports
                .iter()
                .any(|p| p.from == p.to || p.from >= sites.len() || p.to >= sites.len())
        {
            return Err(Refusal::BadAddress);
        }
        let owners: Vec<_> = sites
            .iter()
            .map(|s| SelfOwner::new(s.scope, s.anchor))
            .collect();
        Ok(Self {
            local_domain: None,
            states: owners.iter().map(State::initial).collect(),
            latest: Vec::with_capacity(4),
            owners,
            sites: sites.to_vec(),
            ports: ports.to_vec(),
        })
    }
    /// Bind ordered pairs only at initialization. The core sees the same
    /// owners and boundary masks with or without this declared realization.
    pub fn with_count_channels(
        sites: &[Site],
        ports: &[Port],
        rules: &[CountChannel],
    ) -> Result<Self, Refusal> {
        let mut f = Self::new(sites, ports)?;
        for &rule in rules {
            let [Some(a), Some(b)] = rule.ports.map(|p| ports.get(p)) else {
                return Err(Refusal::BadAddress);
            };
            if a.to != b.to
                || a.from == b.from
                || rule.width == 0
                || rule.weight == 0
                || a.axis.is_none()
                || b.axis.is_none()
                || f.states[a.to].channel.is_some()
            {
                return Err(Refusal::Unmapped);
            }
            f.states[a.to].channel = Some(rule);
            f.states[a.to].current = Some(0);
        }
        Ok(f)
    }
    /// Install one opaque occurrence handle per site before any input.
    /// Channels are initialized once. The caller retains the exact arena.
    pub fn bound(
        sites: &[Site],
        ports: &[Port],
        rules: &[CountChannel],
        handles: &[afc_core::RelationBinding],
    ) -> Result<Self, Refusal> {
        Self::bound_terms(sites, ports, rules, handles, &vec![None; sites.len()])
    }
    /// The optional three opaque terms are the transported payload. A site
    /// retains its own proposal. Arrival identifies a separate child.
    pub fn bound_terms(
        sites: &[Site],
        ports: &[Port],
        rules: &[CountChannel],
        handles: &[afc_core::RelationBinding],
        terms: &[Option<[u128; 3]>],
    ) -> Result<Self, Refusal> {
        if terms.len() != sites.len() {
            return Err(Refusal::BadAddress);
        }
        let mut f = Self::with_count_channels(sites, ports, rules)?;
        let mut used = BTreeSet::new();
        if handles.len() != sites.len()
            || handles.iter().any(|b| {
                b.arena == 0
                    || b.root == 0
                    || b.site == 0
                    || b.parents != 0
                    || !used.insert((b.arena, b.site))
            })
        {
            return Err(Refusal::BadAddress);
        }
        for (i, s) in sites.iter().enumerate() {
            f.owners[i] = SelfOwner::new_with_terms(s.scope, s.anchor, handles[i], terms[i]);
            f.states[i].binding = handles[i];
        }
        Ok(f)
    }

    /// Limit an isolated owner to an induced Q4 subcomplex. This is an
    /// admission boundary selected at preparation, never a measurement.
    pub fn bind_domain(&mut self, vertices: u16) -> Result<(), Refusal> {
        if self.states.len() != 1
            || !self.ports.is_empty()
            || self.states[0].cut != 0
            || self.local_domain.is_some()
            || vertices & 1 == 0
        {
            return Err(Refusal::BadAddress);
        }
        self.local_domain = Some(vertices);
        Ok(())
    }

    fn local_mask(&self, i: usize) -> BoundaryAdmissibility {
        let mut b = self.sites[i].boundary;
        if let Some(region) = self.local_domain {
            let v = self.states[i].vertex;
            for a in Q4Axis::ALL {
                let neighbour = v.step(a).bits();
                b.adm_e4[a.index()] &= ((region >> neighbour) & 1) as u8;
            }
        }
        b
    }

    /// Read the existing structural continuation relation of this owner.
    pub fn horizon(
        &self,
        i: usize,
    ) -> Result<crate::relations::horizon::Horizon, crate::relations::horizon::Failure> {
        use crate::relations::horizon::{Failure, Horizon};
        let o = self.owners.get(i).ok_or(Failure::InvalidPrefix)?;
        Horizon::from_owner(o, &self.local_mask(i))
    }

    pub fn states(&self) -> &[State] {
        &self.states
    }
    /// Read-only transitions of just the most recent action. Rejections and
    /// working-buffer rollover publish no transitions.
    pub fn motions(&self) -> &[Motion] {
        &self.latest
    }
    pub fn owners(&self) -> &[SelfOwner] {
        &self.owners
    }
    pub fn commit(&mut self, input: Action) -> Result<Effect, Refusal> {
        self.latest.clear();
        match input {
            Action::Local(i, step) => {
                let mut s = *self.sites.get(i).ok_or(Refusal::BadAddress)?;
                s.boundary = self.local_mask(i);
                let owner = self.owners.get_mut(i).ok_or(Refusal::BadAddress)?;
                let start = owner.trace().len();
                let outcome = match step {
                    Input::Edge(axis, eps) => owner.step_edge(s.scope, &s.boundary, axis, eps),
                    Input::Hinge => owner.step_hinge(s.scope, &s.boundary, HingeZero),
                    Input::Dwell => owner.step_dwell(s.scope, &s.boundary, DwellZero),
                }
                .expect("owner constructed from this site");
                match outcome {
                    StepOutcome::Committed => {
                        let m = self.states[i].local(owner, step, s.boundary);
                        self.states[i] = m.after;
                        self.latest.push(m);
                        Ok(Effect::Local(owner.trace().as_slice().get(start).copied()))
                    }
                    StepOutcome::BlockedByBoundary => Err(Refusal::Closed),
                    StepOutcome::CapacityExhausted => Err(Refusal::Capacity),
                }
            }
            Action::Rollover(i) => {
                let owner = self.owners.get_mut(i).ok_or(Refusal::BadAddress)?;
                owner.rollover_cycle_in_place(owner.scope()).expect("owner");
                Ok(Effect::Rolled)
            }
            Action::Forward(i) => self.forward(i),
        }
    }
    fn forward(&mut self, i: usize) -> Result<Effect, Refusal> {
        let p = *self.ports.get(i).ok_or(Refusal::BadAddress)?;
        let axis = p.axis.ok_or(Refusal::Unmapped)?;
        if !p.open {
            return Err(Refusal::Closed);
        }
        let boundary = self.sites[p.to].boundary;
        let (sender, receiver) = if p.from < p.to {
            let (a, b) = self.owners.split_at_mut(p.to);
            (&mut a[p.from], &mut b[0])
        } else {
            let (a, b) = self.owners.split_at_mut(p.from);
            (&mut b[0], &mut a[p.to])
        };
        let (src, dst) = (sender.scope(), receiver.scope());
        // Reserve both sides, including the causal jump at receipt, before folding.
        let emit = sender.node().cut.checked_add(1).ok_or(Refusal::Capacity)?;
        let node = receiver.node();
        let displaced = node.vertex != node.origin_vertex;
        let n =
            if boundary.adm_e4[axis.index()] & 1 == 0 || displaced && boundary.adm_hinge & 1 == 0 {
                0
            } else {
                1 + usize::from(displaced)
            };
        let base = receiver.trace().len();
        if sender.trace().len() >= MAX_TRACE_EVENTS
            || base + 1 + n > MAX_TRACE_EVENTS
            || node.carrier.len() + n > MAX_CARRIER_LEN
            || receiver.received_packets() == u32::MAX
            || node.cut.max(emit).checked_add(1 + n as i64).is_none()
        {
            return Err(Refusal::Capacity);
        }
        let mut ch = BetweenChannel::new(src, dst, u8::from(p.open));
        let pkt = sender
            .fold_for_between(src, dst)
            .expect("owner")
            .ok_or(Refusal::InvalidEnvelope)?;
        ch.send_a_to_b(sender, pkt).expect("fresh admitted channel");
        let received = ch.recv_at_b(receiver).expect("reserved causal receipt");
        let arrival = TurnstileEvent {
            from_scope: received.from_scope,
            to_scope: received.to_scope,
            envelope: received.envelope,
            axis,
        };
        let emitted = sender.node().cut;
        let leg = Leg {
            source_terms: arrival.envelope.inner_carrier.terms(),
            source_binding: arrival.envelope.inner_carrier.binding(),
            port: i,
            from: src,
            to: dst,
            axis,
            emitted,
            received: receiver.node().cut,
            child: self.states[p.from].tip.filter(|r| r.cut + 1 == emitted),
        };
        let fold = self.states[p.from].advance(
            sender.node(),
            Cause::Fold { port: i, to: dst },
            self.sites[p.from].boundary,
        );
        let receipt = self.states[p.to].advance(receiver.node(), Cause::Receipt(leg), boundary);
        self.latest.extend([fold, receipt]);
        self.states[p.from] = fold.after;
        self.states[p.to] = receipt.after;
        let (result, mid) = receiver
            .turnstile_cuts(dst, &boundary, Some(&arrival))
            .expect("owner");
        assert_ne!(result, StepOutcome::CapacityExhausted);
        if let Some(hinge) = mid {
            let m =
                self.states[p.to].advance(&hinge, Cause::Turnstile(leg, Input::Hinge), boundary);
            self.latest.push(m);
            self.states[p.to] = m.after;
        }
        if result == StepOutcome::Committed {
            let sign = if mid.is_some() {
                LocalContrast::Neg
            } else {
                LocalContrast::Pos
            };
            let m = self.states[p.to].advance(
                receiver.node(),
                Cause::Turnstile(leg, Input::Edge(axis, sign)),
                boundary,
            );
            self.latest.push(m);
            self.states[p.to] = m.after;
        }
        let tail = &receiver.trace().as_slice()[base..];
        assert_eq!(tail.len(), 1 + n);
        Ok(Effect::Delivered(Delivery {
            port: i,
            arrival,
            fold: *sender.trace().as_slice().last().unwrap(),
            receipt: tail[0],
            local: [tail.get(1).copied(), tail.get(2).copied()],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserved_digest_refuses_before_fold() {
        let sites = [
            Site {
                scope: ScopeId::new(1),
                anchor: OctalAnchor::new(0x1e6c316020bc325d),
                boundary: BoundaryAdmissibility::UNIFORM_OPEN,
            },
            Site {
                scope: ScopeId::new(2),
                anchor: OctalAnchor::new(3),
                boundary: BoundaryAdmissibility::UNIFORM_OPEN,
            },
        ];
        let mut f = Fabric::new(
            &sites,
            &[Port {
                from: 0,
                to: 1,
                axis: Some(Q4Axis::E4),
                open: true,
            }],
        )
        .unwrap();
        assert_eq!(f.commit(Action::Forward(0)), Err(Refusal::InvalidEnvelope));
        assert!(f
            .owners()
            .iter()
            .all(|s| s.node().cut == 0 && s.trace().is_empty() && s.received_packets() == 0));
    }
    #[test]
    fn rollover_retains_multiplicity() {
        for more in 0..=1 {
            let mut f = Fabric::new(
                &[Site {
                    scope: ScopeId::new(1),
                    anchor: OctalAnchor::new(8),
                    boundary: BoundaryAdmissibility::UNIFORM_OPEN,
                }],
                &[],
            )
            .unwrap();
            for op in [
                Input::Edge(Q4Axis::E2, LocalContrast::Pos),
                Input::Hinge,
                Input::Dwell,
            ] {
                f.commit(Action::Local(0, op)).unwrap();
            }
            f.commit(Action::Rollover(0)).unwrap();
            for _ in 0..more {
                f.commit(Action::Local(0, Input::Dwell)).unwrap();
            }
            f.commit(Action::Local(
                0,
                Input::Edge(Q4Axis::E2, LocalContrast::Neg),
            ))
            .unwrap();
            assert_eq!(
                f.owners()[0].trace().as_slice()[0].dwell_burst_len,
                1 + more
            );
        }
    }
}

#[cfg(test)]
mod motion_tests {
    use super::*;
    use crate::motion::Response;

    fn setup(axis: Q4Axis) -> ([Site; 3], [Port; 2], CountChannel) {
        let sites = [0, 1, 2].map(|j| Site {
            scope: ScopeId::new(j + 1),
            anchor: OctalAnchor::new((j == 2) as u64),
            boundary: BoundaryAdmissibility::UNIFORM_OPEN,
        });
        let ports = [0, 1].map(|from| Port {
            from,
            to: 2,
            open: true,
            axis: Some([Q4Axis::E3, axis][from]),
        });
        (
            sites,
            ports,
            CountChannel {
                ports: [0, 1],
                width: 3,
                weight: 3,
            },
        )
    }
    fn proof(f: &mut Fabric, owner: usize, sign: LocalContrast) {
        let axis = Q4Axis::ALL[owner];
        for step in [
            Input::Edge(axis, sign),
            Input::Hinge,
            Input::Edge(axis, sign.mirror()),
        ] {
            f.commit(Action::Local(owner, step)).unwrap();
        }
    }
    fn contact(f: &mut Fabric, n: usize) {
        proof(f, 0, LocalContrast::Pos);
        for _ in 0..n {
            proof(f, 1, LocalContrast::Pos)
        }
        f.commit(Action::Forward(0)).unwrap();
        f.commit(Action::Forward(1)).unwrap();
    }
    #[test]
    fn lag_requires_a_prior_contact_and_only_then_changes_the_successor() {
        let (sites, ports, rule) = setup(Q4Axis::E3);
        let mut f = Fabric::with_count_channels(&sites, &ports, &[rule]).unwrap();
        let mut base = Fabric::new(&sites, &ports).unwrap();
        for v in [&mut f, &mut base] {
            contact(v, 1)
        }
        assert_eq!(f.states()[2].contact.unwrap().lag, None);
        for v in [&mut f, &mut base] {
            contact(v, 2)
        }
        let cuts = f.motions();
        assert_eq!(cuts.len(), 4);
        assert!(matches!(cuts[0].cause, Cause::Fold { .. }));
        assert!(matches!(cuts[1].cause, Cause::Receipt(_)));
        assert!(matches!(cuts[2].cause, Cause::Turnstile(_, Input::Hinge)));
        assert!(matches!(
            cuts[3].cause,
            Cause::Turnstile(_, Input::Edge(..))
        ));
        assert_eq!(cuts[1].before.vertex, cuts[1].after.vertex);
        assert_eq!(cuts[1].after, cuts[2].before);
        assert_eq!(cuts[2].after, cuts[3].before);
        assert_eq!(cuts[3].before.current, cuts[3].after.current);
        let contact = f.states()[2].contact.unwrap();
        assert_eq!(contact.legs.map(|l| l.child.unwrap().reclosures), [1, 2]);
        assert_eq!(
            (contact.lag, contact.pressure, contact.attention),
            (Some(-1), 9, Some(-9))
        );
        let k = contact.outer.cut;
        let before = f.states()[2];
        for v in [&mut f, &mut base] {
            v.commit(Action::Rollover(2)).unwrap();
            assert!(v.motions().is_empty());
        }
        assert_eq!(f.states()[2], before);
        for v in [&mut f, &mut base] {
            v.commit(Action::Local(2, Input::Dwell)).unwrap();
        }
        assert_eq!(
            f.motions()[0].response,
            Response::Applied {
                source_cut: k,
                increment: -1
            }
        );
        assert_eq!(
            (f.states()[2].cut, f.states()[2].current),
            (k + 1, Some(-1))
        );
        for v in [&mut f, &mut base] {
            v.commit(Action::Local(2, Input::Dwell)).unwrap();
        }
        assert_eq!(f.states()[2].current, Some(-1));
        assert_eq!(f.motions()[0].response, Response::Unbound);
        assert_eq!(f.owners(), base.owners());
        assert!(base.states()[2].current.is_none());
    }
    #[test]
    fn aliased_pair_and_missing_proof_do_not_bind() {
        let (sites, ports, mut rule) = setup(Q4Axis::E3);
        let mut f = Fabric::with_count_channels(&sites, &ports, &[rule]).unwrap();
        f.commit(Action::Forward(0)).unwrap();
        f.commit(Action::Forward(1)).unwrap();
        assert!(f.states()[2].tip.is_none() && f.states()[2].contact.is_none());
        rule.ports = [1, 1];
        assert!(Fabric::with_count_channels(&sites, &ports, &[rule]).is_err());
        rule.ports = [0, 1];
        rule.width = 0;
        assert!(Fabric::with_count_channels(&sites, &ports, &[rule]).is_err());
    }
    #[test]
    fn blocked_turnstile_is_a_receipt_and_rejected_action_has_no_motion() {
        let (mut sites, ports, rule) = setup(Q4Axis::E3);
        sites[2].boundary.adm_e4[2] = 0;
        let mut f = Fabric::with_count_channels(&sites, &ports, &[rule]).unwrap();
        proof(&mut f, 0, LocalContrast::Pos);
        f.commit(Action::Forward(0)).unwrap();
        assert_eq!(f.motions().len(), 2);
        assert!(matches!(f.motions()[1].cause, Cause::Receipt(_)));
        let before = f.states()[2];
        assert_eq!(
            f.commit(Action::Local(
                2,
                Input::Edge(Q4Axis::E3, LocalContrast::Pos)
            )),
            Err(Refusal::Closed)
        );
        assert_eq!(f.states()[2], before);
        assert!(f.motions().is_empty());
    }
    #[test]
    fn a_jump_does_not_interpolate_or_defer_the_skipped_response() {
        let (sites, ports, rule) = setup(Q4Axis::E3);
        let mut f = Fabric::with_count_channels(&sites, &ports, &[rule]).unwrap();
        contact(&mut f, 1);
        contact(&mut f, 2);
        let k = f.states()[2].cut;
        while f.states()[0].cut < k {
            proof(&mut f, 0, LocalContrast::Pos)
        }
        f.commit(Action::Forward(0)).unwrap();
        assert!(f.motions()[1].after.cut > k + 1);
        assert_eq!(
            f.motions()[1].response,
            Response::MissingSuccessor { source_cut: k }
        );
        assert_eq!(f.states()[2].current, None);
    }
    #[test]
    fn explicit_hinge_and_chiral_reversal_survive_buffer_rotation() {
        let (sites, ports, _) = setup(Q4Axis::E3);
        let mut f = Fabric::new(&sites, &ports).unwrap();
        proof(&mut f, 0, LocalContrast::Pos);
        f.commit(Action::Rollover(0)).unwrap();
        proof(&mut f, 0, LocalContrast::Neg);
        let id = f.states()[0].tip.unwrap();
        assert!(id.flipped && id.reclosures == 1);
        assert_eq!((id.first, id.hinge, id.cut), (4, 5, 6));
    }

    #[test]
    fn a_different_retained_start_cannot_supply_a_lag_operand() {
        let (sites, ports, rule) = setup(Q4Axis::E3);
        let mut f = Fabric::with_count_channels(&sites, &ports, &[rule]).unwrap();
        proof(&mut f, 0, LocalContrast::Pos);
        let first = f.states()[0].tip;
        f.commit(Action::Local(
            0,
            Input::Edge(Q4Axis::E2, LocalContrast::Pos),
        ))
        .unwrap();
        proof(&mut f, 0, LocalContrast::Pos);
        assert_eq!(f.states()[0].local_returns, 2);
        assert_eq!(f.states()[0].tip, first);
        f.commit(Action::Forward(0)).unwrap();
        assert!(matches!(f.motions()[1].cause,Cause::Receipt(leg) if leg.child.is_none()));
    }
    #[test]
    fn collapsed_dwell_before_a_hinge_cannot_certify_the_branch() {
        let (sites, ports, _) = setup(Q4Axis::E3);
        let mut f = Fabric::new(&sites, &ports).unwrap();
        for event in [
            Input::Edge(Q4Axis::E1, LocalContrast::Pos),
            Input::Dwell,
            Input::Hinge,
            Input::Edge(Q4Axis::E1, LocalContrast::Neg),
        ] {
            f.commit(Action::Local(0, event)).unwrap();
        }
        assert_eq!(f.states()[0].cut, 4);
        assert!(f.states()[0].tip.is_none());
        assert_eq!(f.states()[0].local_returns, 0);
    }
}
