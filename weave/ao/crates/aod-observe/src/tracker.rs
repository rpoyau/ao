//! Passive reads of an ordered, committed stream. The owner cannot observe these
//! reads. A caller binds a separate tracker for each run, boundary and lineage
//! and forwards each event exactly once, including across trace rollovers.
//! Cut numbers can skip because dwell and reception have different accounting.
//! The caller must supply complete evidence. Gaps alone cannot establish loss.

use crate::closure::{certify_three, local_step, LineageClosure, Span};
use afc_core::{CarrierAtom, CommitEvent, CommitKind, CommitTrace, OctalAnchor, ScopeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackError {
    WrongLineage,
    NonMonotoneCut,
    InvalidEvent,
    CounterExhausted,
}

// Validate the native shape independently of any closure or flux projection.
// Packet integrity and source authenticity require the original transport evidence.
pub(crate) fn validate(e: &CommitEvent) -> Result<(), TrackError> {
    let valid = match e.kind {
        CommitKind::EdgeStep => {
            matches!(e.atom, CarrierAtom::Contrast(_))
                && e.incoming
                    .axis()
                    .is_some_and(|axis| e.prev_vertex.step(axis) == e.vertex)
                && e.cert_digest == 0
        }
        CommitKind::HingeEntry => {
            e.prev_vertex == e.vertex
                && e.atom == CarrierAtom::HINGE
                && e.dwell_burst_len == 0
                && e.cert_digest == 0
        }
        CommitKind::DwellStep => {
            e.prev_vertex == e.vertex && e.atom == CarrierAtom::DWELL && e.cert_digest == 0
        }
        CommitKind::FoldUp | CommitKind::ExposeDown | CommitKind::BetweenRecv => {
            e.atom == CarrierAtom::HINGE && e.cert_digest != 0
        }
    };
    if valid {
        Ok(())
    } else {
        Err(TrackError::InvalidEvent)
    }
}

/// One slot with two retained local events. One new event costs at most one
/// call to the three-event native predicate. No heap allocation or history scan.
/// Keep this slot through rollover. Create a new slot for an independent run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracker {
    key: Option<(ScopeId, OctalAnchor, u32)>,
    span: Span,
    retained_start: Option<afc_core::Q4Vertex>,
    tail: [Option<CommitEvent>; 2],
    pub first: Option<i64>,
    pub latest: Option<i64>,
    pub reads: u64,
    pub calls: u64,
    /// Every structural pair, including a possible return at another start.
    pub local_returns: u64,
    /// Only compatible completions at this lineage's first retained start.
    pub returns: u64,
    pub bips: u64,
}

impl Tracker {
    /// Bind before the first record. Default instead binds at first valid input.
    pub fn new(scope: ScopeId, anchor: OctalAnchor, lineage_id: u32) -> Self {
        Self {
            key: Some((scope, anchor, lineage_id)),
            ..Self::default()
        }
    }

    pub fn key(&self) -> Option<(ScopeId, OctalAnchor, u32)> {
        self.key
    }

    /// Events rejected for identity, ordering, shape or overflow leave the
    /// entire reader unchanged. No return is inferred from a fold or receipt.
    pub fn observe(
        &mut self,
        event: &CommitEvent,
        lineage_id: u32,
    ) -> Result<Option<LineageClosure>, TrackError> {
        let key = (event.scope, event.anchor, lineage_id);
        if self.key.is_some_and(|known| known != key) {
            return Err(TrackError::WrongLineage);
        }
        let mut span = self.span;
        let continuous = span.push(event).ok_or(TrackError::NonMonotoneCut)?;
        validate(event)?;
        let local = local_step(event);
        let candidate = local && continuous && self.tail[0].is_some() && self.tail[1].is_some();
        let witness = match &self.tail {
            [Some(first), Some(second)] if candidate => certify_three(first, second, event),
            _ => None,
        };
        let mut retained = self.retained_start;
        let compatible =
            witness.filter(|w| *retained.get_or_insert(w.start_vertex) == w.start_vertex);
        let closure = compatible.map(|w| LineageClosure {
            lineage_id,
            cut: w.commit_cut,
            is_origin: self.first.is_none(),
            rd: w.rd,
        });
        let bump = |count: u64, advance: bool| {
            count
                .checked_add(u64::from(advance))
                .ok_or(TrackError::CounterExhausted)
        };
        let reads = bump(self.reads, true)?;
        let calls = bump(self.calls, candidate)?;
        let local_returns = bump(self.local_returns, witness.is_some())?;
        let returns = bump(self.returns, closure.is_some())?;
        let bips = bump(self.bips, closure.is_some_and(|c| !c.is_origin))?;

        self.key = Some(key);
        self.span = span;
        self.retained_start = retained;
        self.local_returns = local_returns;
        self.reads = reads;
        self.calls = calls;
        self.returns = returns;
        self.bips = bips;
        if let Some(c) = closure {
            self.first.get_or_insert(c.cut);
            self.latest = Some(c.cut);
        }
        if witness.is_some() {
            self.tail = [None, None];
        } else if local {
            self.tail = [if continuous { self.tail[1] } else { None }, Some(*event)];
        }
        Ok(closure)
    }

    /// Compatibility with the original detached probes. No scratch is used.
    /// Invalid input yields no certificate. Prefer observe for error details.
    pub fn accept(
        &mut self,
        event: &CommitEvent,
        lineage_id: u32,
        _scratch: &mut CommitTrace,
    ) -> Option<LineageClosure> {
        self.observe(event, lineage_id).ok().flatten()
    }
}

/// One native directed Q4 contribution retaining its ordered endpoints and cut.
/// The third term belongs to the entering region in the native Stokes identity.
/// An emitted SheddicPath or a SADAR magnitude requires separate evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovingSlice<'a> {
    pub event: &'a CommitEvent,
    pub region_t: u16,
    pub region_t1: u16,
    pub cross: i128,
    pub removed: i128,
    pub entered: i128,
    pub after: i128,
}

/// Read one signed edge against both memberships. Non-edges have no crossing.
/// A valid edge entirely inside or outside the region has a zero projection.
pub fn moving_stokes(
    event: &CommitEvent,
    region_t: u16,
    region_t1: u16,
) -> Result<Option<MovingSlice<'_>>, TrackError> {
    validate(event)?;
    let (CommitKind::EdgeStep, CarrierAtom::Contrast(sign)) = (event.kind, event.atom) else {
        return Ok(None);
    };
    let outward = |members: u16| {
        let from = (members >> event.prev_vertex.bits()) & 1;
        let to = (members >> event.vertex.bits()) & 1;
        i128::from(sign.sign_i8()) * (i128::from(from) - i128::from(to))
    };
    Ok(Some(MovingSlice {
        event,
        region_t,
        region_t1,
        cross: outward(region_t),
        removed: outward(region_t & !region_t1),
        entered: outward(region_t1 & !region_t),
        after: outward(region_t1),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audit_moving_boundary_stokes, extract_lineage_closures};
    use afc_core::{
        BlindNode, BoundaryAdmissibility, DwellZero, HalfOpenWindow, HingeZero, LocalContrast,
        Q4Axis, Q4Vertex,
    };

    const OPEN: BoundaryAdmissibility = BoundaryAdmissibility::UNIFORM_OPEN;
    const L: u32 = 7;

    use ao_runtime::mapped::{Action, Effect, Fabric, Input, Site};

    // The owner receives only local actions. Compare the live motion,
    // read-only cursor and independent batch scan on the same commitments.
    fn compare_stream(inputs: impl IntoIterator<Item = Input>) -> (Fabric, Tracker) {
        let mut native = Fabric::new(
            &[Site {
                scope: ScopeId::ROOT,
                anchor: OctalAnchor::ROOT,
                boundary: OPEN,
            }],
            &[],
        )
        .unwrap();
        let mut track = Tracker::default();
        let mut emitted = Vec::new();
        for input in inputs {
            let Effect::Local(event) = native.commit(Action::Local(0, input)).unwrap() else {
                unreachable!()
            };
            let state = native.states()[0];
            let got = event.and_then(|e| track.observe(&e, L).unwrap());
            let fresh = state.tip.filter(|r| r.cut == state.cut);
            assert_eq!(got.map(|c| c.cut), fresh.map(|r| r.cut));
            assert_eq!(track.local_returns, state.local_returns);
            assert_eq!(track.returns, state.tip.map_or(0, |r| 1 + r.reclosures));
            assert_eq!(track.bips, state.tip.map_or(0, |r| r.reclosures));
            if let Some(c) = got {
                assert_eq!(c.rd, 3 + state.completed_dwell as usize);
                emitted.push(c);
            }
        }
        let trace = native.owners()[0].trace();
        assert_eq!(emitted, extract_lineage_closures(trace, L));
        assert_eq!(track.reads as usize, trace.len());
        assert!(track.calls <= track.reads);
        (native, track)
    }

    #[test]
    fn all_six_step_streams_match_batch() {
        // Four contrast/axis pairs, hinge and dwell. All 46,656 choices include
        // incomplete, overlapping, repeated and orientation-reversed candidates.
        let alphabet = [
            Input::Hinge,
            Input::Dwell,
            Input::Edge(Q4Axis::E1, LocalContrast::Neg),
            Input::Edge(Q4Axis::E1, LocalContrast::Pos),
            Input::Edge(Q4Axis::E2, LocalContrast::Neg),
            Input::Edge(Q4Axis::E2, LocalContrast::Pos),
        ];
        for mut code in 0..alphabet.len().pow(6) {
            compare_stream((0..6).map(|_| {
                let event = alphabet[code % alphabet.len()];
                code /= alphabet.len();
                event
            }));
        }
    }

    #[test]
    fn mirror_and_arbitrary_post_hinge_dwell_leave_one_completion() {
        for axis in Q4Axis::ALL {
            for sign in [LocalContrast::Pos, LocalContrast::Neg] {
                for m in [0, 1, 2, 3, 4, 5, 6, 7, 255, 256, 257, 10_001] {
                    let word = [Input::Edge(axis, sign), Input::Hinge]
                        .into_iter()
                        .chain(std::iter::repeat_n(Input::Dwell, m))
                        .chain([Input::Edge(axis, sign.mirror())]);
                    let (native, track) = compare_stream(word);
                    let owner = &native.owners()[0];
                    let w = crate::certify_minimal_closure(owner.trace()).unwrap();
                    assert_eq!((w.dwell_m, w.rd, w.outward), (m, 3 + m, sign));
                    assert_eq!((track.returns, track.bips, track.reads), (1, 0, 3));
                    assert_eq!(owner.node().carrier.ledger_counts().dwell, u16::from(m > 0));
                    assert_eq!(
                        crate::classify_motif(&owner.node().carrier, true, m),
                        crate::MotifName::Monon
                    );
                }
            }
        }
    }

    #[test]
    fn missing_or_displaced_hinge_bad_vertex_and_forged_burst_are_rejected() {
        let a = Input::Edge(Q4Axis::E1, LocalContrast::Pos);
        let b = Input::Edge(Q4Axis::E1, LocalContrast::Neg);
        let other = Input::Edge(Q4Axis::E2, LocalContrast::Neg);
        let [h, d] = [Input::Hinge, Input::Dwell];
        for word in [
            vec![a, d, b],
            vec![a, d, h, b],
            vec![a, h, h, b],
            vec![a, h, d, other],
            vec![a, h, d, a],
        ] {
            let (native, track) = compare_stream(word);
            assert_eq!(track.local_returns, 0);
            assert!(crate::certify_minimal_closure(native.owners()[0].trace()).is_none());
        }
        let (native, _) = compare_stream([a, h, d, b]);
        let mut forged = CommitTrace::new();
        let mut tracker = Tracker::default();
        for mut e in native.owners()[0].trace().as_slice().iter().copied() {
            if e.cut == 4 {
                e.dwell_burst_len = 2;
            }
            assert!(forged.push(e));
            assert_eq!(tracker.observe(&e, L), Ok(None));
        }
        assert!(crate::certify_minimal_closure(&forged).is_none());
        assert!(extract_lineage_closures(&forged, L).is_empty());
    }

    #[test]
    fn foreign_local_return_is_consumed_without_rebasing_the_lineage() {
        let a = Input::Edge(Q4Axis::E1, LocalContrast::Pos);
        let b = Input::Edge(Q4Axis::E1, LocalContrast::Neg);
        let x = Input::Edge(Q4Axis::E2, LocalContrast::Pos);
        let y = Input::Edge(Q4Axis::E2, LocalContrast::Neg);
        let [h, d] = [Input::Hinge, Input::Dwell];
        let (native, track) = compare_stream([a, h, d, b, x, a, h, b, y, b, h, d, d, d, a]);
        assert_eq!((track.local_returns, track.returns, track.bips), (3, 2, 1));
        assert_eq!((track.first, track.latest), (Some(4), Some(15)));
        assert!(native.states()[0].tip.unwrap().flipped);
    }

    #[test]
    fn rollover_keeps_the_origin_and_unfinished_candidate() {
        let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
        let mut trace = CommitTrace::new();
        let mut track = Tracker::new(node.scope, node.anchor, L);
        for m in [0, 1, 2] {
            node.step_edge(&OPEN, Q4Axis::E1, LocalContrast::Pos, &mut trace);
            node.step_hinge(&OPEN, HingeZero, &mut trace);
            for e in trace.as_slice() {
                assert_eq!(track.observe(e, L), Ok(None));
            }
            node.rollover_working_buffers(&mut trace);
            for _ in 0..m {
                node.step_dwell(&OPEN, DwellZero, &mut trace);
            }
            assert!(trace.is_empty());
            node.step_edge(&OPEN, Q4Axis::E1, LocalContrast::Neg, &mut trace);
            let result = track.observe(&trace.as_slice()[0], L).unwrap();
            assert_eq!(result.map(|c| (c.is_origin, c.rd)), Some((m == 0, 3 + m)));
            node.rollover_working_buffers(&mut trace);
        }
        assert_eq!((track.returns, track.bips), (3, 2));
        assert_eq!((track.first, track.latest), (Some(3), Some(12)));
    }

    #[test]
    fn exposing_a_different_trajectory_cannot_splice_a_return() {
        // Equal endpoints and opposite contrasts are insufficient when the
        // exposed vertex differs from the outward step's destination.
        for axis in [Q4Axis::E1, Q4Axis::E2] {
            let mut source = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
            let mut node = source;
            let mut trace = CommitTrace::new();
            source.step_edge(&OPEN, axis, LocalContrast::Pos, &mut trace);
            let envelope = source.fold_up(&mut trace).unwrap();
            trace.clear_in_place();
            node.step_edge(&OPEN, Q4Axis::E1, LocalContrast::Pos, &mut trace);
            node.fold_up(&mut trace).unwrap();
            node.expose_down(&envelope, &mut trace).unwrap();
            node.step_hinge(&OPEN, HingeZero, &mut trace);
            node.step_edge(&OPEN, axis, LocalContrast::Neg, &mut trace);
            let mut track = Tracker::default();
            for event in trace.as_slice() {
                let got = track.observe(event, L).unwrap();
                assert_eq!(got.is_some(), axis == Q4Axis::E1 && event.cut == node.cut);
            }
            assert_eq!(track.returns, u64::from(axis == Q4Axis::E1));
            assert_eq!(
                track.returns as usize,
                extract_lineage_closures(&trace, L).len()
            );
        }
    }

    #[test]
    fn rejected_input_is_atomic() {
        let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
        let mut trace = CommitTrace::new();
        node.step_edge(&OPEN, Q4Axis::E1, LocalContrast::Pos, &mut trace);
        node.step_hinge(&OPEN, HingeZero, &mut trace);
        node.step_edge(&OPEN, Q4Axis::E1, LocalContrast::Neg, &mut trace);
        let [first, hinge, back] = trace.as_slice() else {
            unreachable!()
        };
        let mut track = Tracker::default();
        track.observe(first, L).unwrap();
        let before = track.clone();
        assert_eq!(track.observe(first, L), Err(TrackError::NonMonotoneCut));
        assert_eq!(track.observe(hinge, L + 1), Err(TrackError::WrongLineage));
        let foreign = CommitEvent {
            scope: ScopeId::new(1),
            ..*hinge
        };
        assert_eq!(track.observe(&foreign, L), Err(TrackError::WrongLineage));
        let moved = CommitEvent {
            anchor: OctalAnchor::new(1),
            ..*hinge
        };
        assert_eq!(track.observe(&moved, L), Err(TrackError::WrongLineage));
        let invalid = CommitEvent {
            atom: CarrierAtom::DWELL,
            ..*hinge
        };
        assert_eq!(track.observe(&invalid, L), Err(TrackError::InvalidEvent));
        assert_eq!(track, before);
        track.observe(hinge, L).unwrap();
        let malformed = CommitEvent {
            vertex: Q4Vertex::ORIGIN.step(Q4Axis::E2),
            ..*back
        };
        let before = track.clone();
        assert_eq!(track.observe(&malformed, L), Err(TrackError::InvalidEvent));
        assert_eq!(track, before);
        track.calls = u64::MAX;
        let full = track.clone();
        assert_eq!(track.observe(back, L), Err(TrackError::CounterExhausted));
        assert_eq!(track, full);
        assert!(before.clone().observe(back, L).unwrap().unwrap().is_origin);
    }

    #[test]
    fn moving_slices_keep_incidence_and_match_native_stokes() {
        let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
        let mut trace = CommitTrace::new();
        for axis in Q4Axis::ALL {
            node.step_edge(&OPEN, axis, LocalContrast::Pos, &mut trace);
            node.step_hinge(&OPEN, HingeZero, &mut trace);
            node.step_edge(&OPEN, axis, LocalContrast::Neg, &mut trace);
        }
        let window = HalfOpenWindow::new(0, node.cut).unwrap();
        for (before, after) in [
            (0, 0),
            (3, 10),
            (10, 3),
            (1, 1),
            (0, u16::MAX),
            (u16::MAX, 0),
            (1, 2),
        ] {
            let mut totals = [0i128; 4];
            for e in trace.as_slice() {
                let Some(v) = moving_stokes(e, before, after).unwrap() else {
                    assert_eq!(e.kind, CommitKind::HingeEntry);
                    continue;
                };
                assert_eq!(v.event, e);
                assert_eq!(v.cross - v.removed + v.entered, v.after);
                for (total, x) in totals
                    .iter_mut()
                    .zip([v.cross, v.removed, v.entered, v.after])
                {
                    *total += x;
                }
            }
            let report = audit_moving_boundary_stokes(&trace, before, after, window);
            assert_eq!(
                totals,
                [
                    report.phi_cross,
                    report.phi_sweep,
                    report.phi_shedding,
                    report.phi_mov_boundary
                ]
            );
        }
    }
}
