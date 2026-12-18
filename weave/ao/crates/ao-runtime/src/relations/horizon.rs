//! Finite local continuation relation. Every prefix gets its own native carrier.
//! This relation has no probability measure, preferred index, time step to
//! distance map, transfer operation or observer-to-engine channel.
use super::Bound;
use crate::mapped::Input;
use crate::motion::Motion;
use afc_core::{
    BoundaryAdmissibility, CarrierAtom, DirectedQ4State, DwellZero, HingeZero, LocalContrast,
    Q4Axis, SelfOwner, StepOutcome, MAX_CARRIER_LEN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alternative {
    Edge(Q4Axis, LocalContrast),
    Hinge,
    Dwell,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    InvalidPrefix,
    Refused,
    Capacity,
    Window,
    Budget,
    Overflow,
}

/// There are at most eight signed H1 slots and one fibre slot at a crown.
#[derive(Clone, Copy)]
pub struct Horizon {
    slots: [Option<Alternative>; 9],
    len: usize,
}
impl Horizon {
    fn append(&mut self, action: Alternative) {
        self.slots[self.len] = Some(action);
        self.len += 1;
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = Alternative> + '_ {
        self.slots[..self.len].iter().flatten().copied()
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Structural alternatives only. A weight cannot add or remove a port.
    /// A direct extension follows another axis on the current side. After
    /// the hinge either side may continue, including on the ancestral axis.
    pub(crate) fn from_owner(o: &SelfOwner, b: &BoundaryAdmissibility) -> Result<Self, Failure> {
        let mut h = Self {
            slots: [None; 9],
            len: 0,
        };
        let n = o.node();
        let incoming = n.incoming.axis().ok_or(Failure::InvalidPrefix)?;
        match n.carrier.as_slice().last().ok_or(Failure::InvalidPrefix)? {
            CarrierAtom::Contrast(sign) => {
                for q in DirectedQ4State::new(n.vertex, incoming).non_backtracking_successors() {
                    if b.adm_e4[q.incoming.index()] & 1 != 0 {
                        h.append(Alternative::Edge(q.incoming, *sign));
                    }
                }
                if b.adm_hinge & 1 != 0 {
                    h.append(Alternative::Hinge);
                }
            }
            CarrierAtom::Zero(_) => {
                for axis in Q4Axis::ALL {
                    if b.adm_e4[axis.index()] & 1 != 0 {
                        h.append(Alternative::Edge(axis, LocalContrast::Neg));
                        h.append(Alternative::Edge(axis, LocalContrast::Pos));
                    }
                }
                // Dwell has no spatial axis. Count it once per fibre.
                if b.adm_dwell & 1 != 0 {
                    h.append(Alternative::Dwell);
                }
            }
        }
        Ok(h)
    }
}

fn commit(
    o: &mut SelfOwner,
    b: &BoundaryAdmissibility,
    event: Alternative,
) -> Result<Input, Failure> {
    let sc = o.scope();
    let input = match event {
        Alternative::Edge(axis, sign) => Input::Edge(axis, sign),
        Alternative::Hinge => Input::Hinge,
        Alternative::Dwell => Input::Dwell,
    };
    let outcome = match input {
        Input::Edge(axis, s) => o.step_edge(sc, b, axis, s),
        Input::Hinge => o.step_hinge(sc, b, HingeZero),
        Input::Dwell => o.step_dwell(sc, b, DwellZero),
    }
    .map_err(|_| Failure::InvalidPrefix)?;
    match outcome {
        StepOutcome::Committed => Ok(input),
        StepOutcome::BlockedByBoundary => Err(Failure::Refused),
        StepOutcome::CapacityExhausted => Err(Failure::Capacity),
    }
}

/// Counts of possible words ending on an edge or on a hinge/dwell. A word
/// includes its input. The counts are a projection, never a replacement
/// for a particular ordered history.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cardinality {
    pub edges: u128,
    pub fibre: u128,
}
impl Cardinality {
    pub fn total(&self) -> Result<u128, Failure> {
        self.edges.checked_add(self.fibre).ok_or(Failure::Overflow)
    }
    fn advance(self, b: &BoundaryAdmissibility) -> Result<Self, Failure> {
        let d = b.adm_e4.iter().filter(|&&x| x & 1 != 0).count() as u128;
        let combine = |a: u128, k: u128, c: u128, l: u128| {
            a.checked_mul(k)
                .and_then(|x| x.checked_add(c.checked_mul(l)?))
                .ok_or(Failure::Overflow)
        };
        Ok(Self {
            edges: combine(self.edges, d.saturating_sub(1), self.fibre, 2 * d)?,
            fibre: combine(
                self.edges,
                u128::from(b.adm_hinge & 1),
                self.fibre,
                u128::from(b.adm_dwell & 1),
            )?,
        })
    }
}

/// One occurrence in a prefix tree. A local cut alone does not identify the
/// occurrence. Parent and ordinal are retained for exact reconstruction.
pub struct Prefix<'a> {
    pub site: usize,
    pub ordinal: u64,
    pub parent: Option<u64>,
    pub action: Alternative,
    /// Value copy of this branch's transition, including trace-free dwell.
    pub motion: Motion,
    pub owner: &'a SelfOwner,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    pub site: usize,
    pub horizon: usize,
    pub visited: u64,
}
impl Bound {
    pub fn initial_horizon(&self, site: usize) -> Result<Horizon, Failure> {
        let owner = self.owners.get(site).ok_or(Failure::InvalidPrefix)?;
        Horizon::from_owner(owner, &self.masks[site])
    }
    /// Exact support polynomial evaluated using the chart masks. No walks.
    pub fn cardinalities(&self, site: usize, window: usize) -> Result<Vec<Cardinality>, Failure> {
        self.initial_horizon(site)?;
        if !(1..=MAX_CARRIER_LEN).contains(&window) {
            return Err(Failure::Window);
        }
        let mut c = Cardinality { edges: 1, fibre: 0 };
        let mut out = vec![c];
        for _ in 1..window {
            c = c.advance(&self.masks[site])?;
            c.total()?;
            out.push(c);
        }
        Ok(out)
    }

    /// Traverse every word for every committed source on private carriers.
    /// Budget is checked for the sum of all local reads before a single
    /// callback. No cross-source time alignment or joint trajectory is assumed.
    pub fn visit_support(
        &self,
        window: usize,
        budget: u64,
        emit: impl FnMut(Prefix<'_>),
    ) -> Result<Vec<Extent>, Failure> {
        self.walk(window, budget, false, emit)
    }
    fn walk(
        &self,
        window: usize,
        budget: u64,
        reverse: bool,
        mut emit: impl FnMut(Prefix<'_>),
    ) -> Result<Vec<Extent>, Failure> {
        if !(1..=MAX_CARRIER_LEN).contains(&window) {
            return Err(Failure::Window);
        }
        let mut allowance = budget as u128;
        for input in &self.inputs {
            if input.outcome != StepOutcome::Committed {
                continue;
            }
            for c in self.cardinalities(input.site, window)? {
                allowance = allowance.checked_sub(c.total()?).ok_or(Failure::Budget)?;
            }
        }
        let mut out = Vec::new();
        let mut ordinal = 0u64;
        // A depth-first visit retains one snapshot per ancestor. The recording
        // callback cannot select, enqueue or cancel any subsequent operation.
        for input in &self.inputs {
            if input.outcome != StepOutcome::Committed {
                continue;
            }
            let site = input.site;
            let b = &self.masks[site];
            let first = ordinal;
            let mut stack = Vec::with_capacity(window);
            let mut lineage = Vec::with_capacity(window);
            let mut current = self.owners[site];
            let mut motion = *self.initial_motion(site).ok_or(Failure::InvalidPrefix)?;
            let mut parent = None;
            let mut action = Alternative::Edge(input.axis, input.sign);
            loop {
                let id = ordinal;
                ordinal = ordinal.checked_add(1).ok_or(Failure::Overflow)?;
                emit(Prefix {
                    site,
                    ordinal: id,
                    parent,
                    action,
                    motion,
                    owner: &current,
                });
                if stack.len() + 1 < window {
                    let h = Horizon::from_owner(&current, b)?;
                    stack.push((h, 0usize, id));
                    // The next sibling starts at the parent's state, even when
                    // the preceding sibling traversed an entire subtree.
                    lineage.push((current, motion.after));
                }
                loop {
                    let Some((h, next, id)) = stack.last_mut() else {
                        break;
                    };
                    if *next == h.len() {
                        stack.pop();
                        lineage.pop();
                        continue;
                    }
                    let slot = if reverse { h.len() - 1 - *next } else { *next };
                    action = h.slots[slot].ok_or(Failure::InvalidPrefix)?;
                    *next += 1;
                    parent = Some(*id);
                    let (owner, before) = lineage.last().ok_or(Failure::InvalidPrefix)?;
                    current = *owner;
                    let input = commit(&mut current, b, action)?;
                    motion = before.local(&current, input, *b);
                    break;
                }
                if stack.is_empty() {
                    break;
                }
            }
            out.push(Extent {
                site,
                horizon: window,
                visited: ordinal - first,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{Cause, Response};
    use crate::relations::{Cell, Plan};
    use afc_core::{OctalAnchor, ScopeId};

    fn segment() -> Bound {
        let plan = Plan {
            anchor: 0,
            extent: &[1],
            units: &["1"],
            coords: &[&[0], &[1]],
            cells: &[
                Cell {
                    base: 0,
                    code: 0,
                    measure: "1",
                    faces: &[],
                },
                Cell {
                    base: 1,
                    code: 1,
                    measure: "1",
                    faces: &[],
                },
                Cell {
                    base: 0,
                    code: 2,
                    measure: "1",
                    faces: &[(0, -1), (1, 1)],
                },
            ],
            ports: &[(0, 1, 0), (1, 0, 0)],
            roots: &[None, None],
            relations: &[],
            seeds: &[(0, 1)],
            regions: &[],
        };
        Bound::mount(plan).unwrap()
    }

    #[test]
    fn visitation_order_preserves_the_exact_set() {
        let b = segment();
        let original = b.owners().to_vec();
        let all = |reverse| {
            let mut seen = std::collections::BTreeMap::new();
            b.walk(8, 10000, reverse, |p| {
                let key = format!("{:?}", p.owner.trace().as_slice());
                let index = (p.owner.node().cut, key, p.owner.node().active_dwell_burst);
                assert!(seen
                    .insert(index, (p.owner.node().carrier, p.motion))
                    .is_none());
            })
            .unwrap();
            seen
        };
        assert_eq!(all(false), all(true));
        assert_eq!(b.owners(), original);
    }

    #[test]
    fn each_transition_continues_its_own_parent_including_dwell() {
        let b = segment();
        let seed = *b.initial_motion(0).unwrap();
        assert_eq!((seed.before.cut, seed.after.cut), (0, 1));
        assert!(b.initial_motion(1).is_none());
        assert!(b.initial_motion(usize::MAX).is_none());
        let mut seen: Vec<Motion> = Vec::new();
        let mut repeat_dwell = false;
        b.visit_support(6, 1000, |p| {
            let m = p.motion;
            assert_eq!(seen.len() as u64, p.ordinal);
            if let Some(id) = p.parent {
                assert_eq!(m.before, seen[id as usize].after);
            } else {
                assert_eq!(m, seed);
            }
            assert_eq!(m.before.scope, p.owner.scope());
            assert_eq!(m.after.scope, p.owner.scope());
            assert_eq!(m.before.cut + 1, m.after.cut);
            assert_eq!(m.after.cut, p.owner.node().cut);
            assert_eq!(m.after.vertex, p.owner.node().vertex);
            assert_eq!(m.after.active_dwell, p.owner.node().active_dwell_burst);
            assert_eq!(m.mask, b.masks[p.site]);
            assert_eq!(m.response, Response::Unbound);
            assert!(m.after.contact.is_none() && m.after.current.is_none());
            let expected = match p.action {
                Alternative::Edge(a, s) => Input::Edge(a, s),
                Alternative::Hinge => Input::Hinge,
                Alternative::Dwell => Input::Dwell,
            };
            assert_eq!(m.cause, Cause::Local(expected));
            if p.action == Alternative::Dwell {
                assert_eq!(m.before.vertex, m.after.vertex);
                assert!(p.owner.trace().as_slice().last().unwrap().cut < m.after.cut);
                repeat_dwell |= p.owner.node().active_dwell_burst > 1;
            }
            seen.push(m);
        })
        .unwrap();
        assert!(repeat_dwell);
        assert_eq!(b.initial_motion(0), Some(&seed));
        assert_eq!(b.owners()[0].node().cut, 1);
    }

    #[test]
    fn no_transition_or_prefix_for_missing_or_blocked_seeds() {
        let plan = segment().plan;
        for p in [Plan { seeds: &[], ..plan }, Plan { ports: &[], ..plan }] {
            let b = Bound::mount(p).unwrap();
            assert!(b.initial_motion(0).is_none());
            assert_eq!(b.owners()[0].node().cut, 0);
            assert!(b
                .visit_support(6, 0, |_| panic!("uncommitted seed"))
                .unwrap()
                .is_empty());
        }
    }

    #[test]
    fn saturation_removes_dwell_only_and_weights_do_not_edit_support() {
        let mut b = BoundaryAdmissibility::UNIFORM_OPEN;
        let mut x = SelfOwner::new(ScopeId::new(8), OctalAnchor::ROOT);
        for a in [
            Alternative::Edge(Q4Axis::E1, LocalContrast::Neg),
            Alternative::Hinge,
        ] {
            commit(&mut x, &b, a).unwrap();
        }
        let choices = |m| {
            Horizon::from_owner(&x, &m)
                .unwrap()
                .iter()
                .collect::<Vec<_>>()
        };
        let all = choices(b);
        assert_eq!(all.len(), 9);
        b.weight_dwell = 0;
        b.weight_pos = 0;
        b.weights_e4 = [0; 4];
        assert_eq!(choices(b), all);
        b.adm_dwell = 0;
        assert_eq!(choices(b), all[..8]);
        assert_eq!(
            x.node().carrier.as_slice().last(),
            Some(&CarrierAtom::HINGE)
        );
    }
    #[test]
    fn refuse_bad_windows_before_emission() {
        let b = segment();
        let mut calls = 0;
        assert_eq!(b.visit_support(8, 2, |_| calls += 1), Err(Failure::Budget));
        for w in [0, MAX_CARRIER_LEN + 1] {
            assert_eq!(
                b.visit_support(w, u64::MAX, |_| calls += 1),
                Err(Failure::Window)
            );
        }
        assert_eq!(calls, 0);
        assert_eq!(
            b.initial_horizon(0).unwrap().iter().collect::<Vec<_>>(),
            [Alternative::Hinge]
        );
        assert!(b.initial_horizon(1).is_err());
    }
}
