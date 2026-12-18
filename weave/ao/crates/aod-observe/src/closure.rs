//! Read-only post-commit closure detector, corrected Monon..Hexon motif naming,
//! boundary-driven exhaustive Q4 1-/2-/3-leg audit, and half-open `delta_bip`
//! with single global origin subtraction.

use afc_core::{
    BlindNode, BoundaryAdmissibility, CarrierAtom, CommitEvent, CommitKind, CommitTrace, DwellZero,
    HalfOpenWindow, HingeZero, LocalContrast, OctalAnchor, OrderedCarrier, Q4Axis, Q4Vertex,
    ScopeId, StepOutcome,
};

/// Read-only Stratum-1 motif names (never present in Stratum-0 `afc-core`).
///
/// R01 correction:
/// - Minimal closed return cycle `eps 0_H (0_D)^m (-eps)` (`m >= 0`) is `Monon`.
/// - An unclosed single-edge step is `OpenEdge` (never `Monon`).
/// - Seated coupled 2-cycle is `Duad`; open `[0_D, 0_H]` is `Duon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotifName {
    OpenEdge,
    Monon,
    Dimonon,
    Dion,
    Duon,
    Duad,
    Trion,
    Tetron,
    Hexon,
}

/// Certified minimal closure witness `M_{eps,m} = eps 0_H (0_D)^m (-eps)`, `m >= 0`,
/// with retained-start vertex return on `Q4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosureWitness {
    pub start_vertex: Q4Vertex,
    pub end_vertex: Q4Vertex,
    pub outward: LocalContrast,
    pub reflected: LocalContrast,
    pub dwell_m: usize,
    pub rd: usize,
    pub commit_cut: i64,
}

/// Count omitted native dwell cuts since the last local event. A receipt
/// can advance the receiving clock to the sender's cut, so that jump is
/// transport, never local dwell. A fold or exposure costs one recorded cut.
/// This only cross-checks a complete native stream. It cannot authenticate
/// missing packets or reconstruct actions hidden by a causal clock jump.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Span {
    previous: Option<i64>,
    dwell: u64,
}

impl Span {
    pub(crate) fn push(&mut self, event: &CommitEvent) -> Option<bool> {
        if let Some(prev) = self.previous {
            if event.cut <= prev {
                return None;
            }
            if event.kind != CommitKind::BetweenRecv {
                self.dwell = self.dwell.checked_add(event.cut.abs_diff(prev) - 1)?;
            }
        }
        self.previous = Some(event.cut);
        if event.kind == CommitKind::DwellStep {
            self.dwell = self.dwell.checked_add(1)?;
        }
        if local_step(event) {
            let elapsed = std::mem::take(&mut self.dwell);
            return Some(elapsed == u64::from(event.dwell_burst_len));
        }
        Some(true)
    }
}

// Batch projection keeps the interval check attached to its destination,
// so a pre-hinge dwell cannot disappear when the owner resets its counter.
fn projected(trace: &CommitTrace) -> impl Iterator<Item = Option<(bool, &CommitEvent)>> {
    let mut span = Span::default();
    let key = trace.as_slice().first().map(|e| (e.scope, e.anchor));
    trace.as_slice().iter().filter_map(move |e| {
        if Some((e.scope, e.anchor)) != key || crate::tracker::validate(e).is_err() {
            return Some(None);
        }
        let Some(consistent) = span.push(e) else {
            return Some(None);
        };
        local_step(e).then_some(Some((consistent, e)))
    })
}

/// Inspect a committed Stratum-0 trace (produced by admissibility-driven `BlindNode`
/// with zero-dwell `CommitTrace` retention) and certify minimal closure strictly when:
/// 1. Walk returns to retained start vertex (`start_vertex == end_vertex`).
/// 2. Committed sequence is `[EdgeStep(eps), HingeEntry(0_H), EdgeStep(-eps)]` with exact
///    dwell multiplicity `dwell_m = last.dwell_burst_len` and `RD = 3 + m`.
/// 3. Structural hinge `0_H` separates outward `eps` and reflected `-eps`.
pub fn certify_minimal_closure(trace: &CommitTrace) -> Option<ClosureWitness> {
    let mut events = projected(trace);
    let (_, first) = events.next()??;
    let (to_hinge, second) = events.next()??;
    let (to_return, last) = events.next()??;
    if !to_hinge || !to_return || events.next().is_some() {
        return None;
    }
    certify_three(first, second, last)
}

pub(crate) fn local_step(event: &CommitEvent) -> bool {
    matches!(event.kind, CommitKind::EdgeStep | CommitKind::HingeEntry)
}

/// Single native predicate shared by the bounded reader and the batch audit.
/// All three events must belong to a continuous local traversal.
pub(crate) fn certify_three(
    first: &CommitEvent,
    second: &CommitEvent,
    last: &CommitEvent,
) -> Option<ClosureWitness> {
    if first.kind != CommitKind::EdgeStep
        || second.kind != CommitKind::HingeEntry
        || last.kind != CommitKind::EdgeStep
        || first.scope != second.scope
        || second.scope != last.scope
        || first.anchor != second.anchor
        || second.anchor != last.anchor
        || first.cut >= second.cut
        || second.cut >= last.cut
        || first.incoming != second.incoming
        || first.vertex != second.prev_vertex
        || second.prev_vertex != second.vertex
        || second.vertex != last.prev_vertex
    {
        return None;
    }

    let start_vertex = first.prev_vertex;
    let end_vertex = last.vertex;
    if start_vertex != end_vertex {
        return None;
    }

    let outward = match first.atom {
        CarrierAtom::Contrast(c) => c,
        _ => return None,
    };
    if second.atom != CarrierAtom::HINGE {
        return None;
    }
    let reflected = match last.atom {
        CarrierAtom::Contrast(c) => c,
        _ => return None,
    };
    if reflected != outward.mirror() {
        return None;
    }

    let dwell_m = last.dwell_burst_len as usize;

    if first.prev_vertex.hamming_distance(first.vertex) != 1
        || last.prev_vertex.hamming_distance(last.vertex) != 1
    {
        return None;
    }

    Some(ClosureWitness {
        start_vertex,
        end_vertex,
        outward,
        reflected,
        dwell_m,
        rd: dwell_m.checked_add(3)?,
        commit_cut: last.cut,
    })
}

/// Extract sequential minimal closures from a multi-cycle committed trace belonging to `lineage_id`,
/// marking strictly the first closure as global origin `C_{i,0}` (`is_origin = true`).
pub fn extract_lineage_closures(trace: &CommitTrace, lineage_id: u32) -> Vec<LineageClosure> {
    let evs: Vec<_> = projected(trace).map_while(|event| event).collect();
    let mut out = Vec::new();
    let mut retained = None;
    let mut i = 0usize;
    while i + 2 < evs.len() {
        let (_, first) = evs[i];
        let (to_hinge, second) = evs[i + 1];
        let (to_return, last) = evs[i + 2];
        if !to_hinge || !to_return {
            i += 1;
            continue;
        }
        if let Some(w) = certify_three(first, second, last) {
            // A foreign self-return still consumes its legs. It does not
            // rebase this lineage or supply its next outbound event.
            i += 3;
            if *retained.get_or_insert(w.start_vertex) != w.start_vertex {
                continue;
            }
            out.push(LineageClosure {
                lineage_id,
                cut: w.commit_cut,
                is_origin: out.is_empty(),
                rd: w.rd,
            });
            continue;
        }
        i += 1;
    }
    out
}

/// Read-only post-commit motif classification over an `OrderedCarrier` + return witness.
///
/// R01 semantic lock:
/// - Minimal closed return cycle `eps 0_H (0_D)^m (-eps)` (`m >= 0`) -> `MotifName::Monon`.
/// - Single unclosed edge -> `MotifName::OpenEdge` (never `Monon`).
/// - Open `[0_D, 0_H]` carrier -> `MotifName::Duon`.
/// - Coupled / 2-hinge closed return -> `MotifName::Duad` (when paired opposite) or `Dimonon`.
pub fn classify_motif(
    carrier: &OrderedCarrier,
    returned_to_start: bool,
    dwell_m: usize,
) -> MotifName {
    let atoms = carrier.as_slice();
    let counts = carrier.ledger_counts();

    // Minimal closed return cycle: eps 0_H (0_D)^m (-eps), m >= 0 => Monon
    // The carrier can store one slot for a burst or spell it out.
    // Equal ledger counts do not preserve the separating hinge.
    if let [CarrierAtom::Contrast(a), CarrierAtom::HINGE, burst @ .., CarrierAtom::Contrast(b)] =
        atoms
    {
        if returned_to_start
            && a.mirror() == *b
            && (burst.len() == dwell_m || (dwell_m > 0 && burst.len() == 1))
            && burst.iter().all(|atom| *atom == CarrierAtom::DWELL)
        {
            return MotifName::Monon;
        }
    }
    // Open Duon [0_D, 0_H] (no active branch closure)
    if counts.hinge == 1 && counts.active_total() == 0 && counts.dwell >= 1 {
        return MotifName::Duon;
    }
    // Coupled 2-hinge seated cycle => Duad vs Dimonon
    if returned_to_start && counts.hinge == 2 && counts.plus == 2 && counts.minus == 2 {
        return MotifName::Duad;
    }
    let active = counts.active_total();
    match (active, counts.hinge, returned_to_start) {
        (1, 0, false) => MotifName::OpenEdge,
        (2, 0, false) => {
            if atoms.len() >= 2 && atoms[0] == atoms[1] {
                MotifName::Dimonon
            } else {
                MotifName::Dion
            }
        }
        (3, _, _) => MotifName::Trion,
        (4, _, true) => MotifName::Tetron,
        (n, _, true) if n >= 6 && n % 2 == 0 => MotifName::Hexon,
        _ => MotifName::OpenEdge,
    }
}

/// Result of exhaustive 1-, 2-, and 3-leg `Q4` walks executed on `BlindNode` under declared `BoundaryAdmissibility`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Q4LegAudit {
    pub leg1_total: usize,
    pub leg1_returns: usize,
    pub leg2_total: usize,
    pub leg2_returns: usize,
    pub leg2_naive_reentries: usize,
    pub leg3_total: usize,
    pub leg3_returns: usize,
    pub dwell_m_certified: [bool; 4], // m = 0, 1, 2, 3
    pub dwell_m2_collapsed_slots: u16,
}

/// Execute all 1-leg (4), 2-leg (16), and 3-leg (64) walks on `BlindNode` from `v0 = 0000`
/// using the declared `BoundaryAdmissibility`, plus `m in {0, 1, 2, 3}` dwell bursts under
/// live `xxxxx... is x` dwell collapse.
pub fn audit_q4_exhaustive_legs_on_boundary(adm: &BoundaryAdmissibility) -> Q4LegAudit {
    let mut leg1_total = 0usize;
    let mut leg1_returns = 0usize;
    for a1 in Q4Axis::ALL {
        let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
        let mut trace = CommitTrace::new();
        if node.step_edge(adm, a1, LocalContrast::Pos, &mut trace) == StepOutcome::Committed {
            leg1_total += 1;
            if node.vertex == Q4Vertex::ORIGIN {
                leg1_returns += 1;
            }
        }
    }

    let mut leg2_total = 0usize;
    let mut leg2_returns = 0usize;
    let mut leg2_naive_reentries = 0usize;
    for a1 in Q4Axis::ALL {
        for a2 in Q4Axis::ALL {
            let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
            let mut trace = CommitTrace::new();
            let s1 = node.step_edge(adm, a1, LocalContrast::Pos, &mut trace);
            let sh = node.step_hinge(adm, HingeZero, &mut trace);
            let s2 = node.step_edge(adm, a2, LocalContrast::Neg, &mut trace);
            if s1 == StepOutcome::Committed
                && sh == StepOutcome::Committed
                && s2 == StepOutcome::Committed
            {
                leg2_total += 1;
                if trace
                    .as_slice()
                    .iter()
                    .filter(|e| e.kind == CommitKind::EdgeStep)
                    .count()
                    == 2
                {
                    leg2_naive_reentries += 1;
                }
                if certify_minimal_closure(&trace).is_some() {
                    leg2_returns += 1;
                }
            }
        }
    }

    let mut leg3_total = 0usize;
    let mut leg3_returns = 0usize;
    for a1 in Q4Axis::ALL {
        for a2 in Q4Axis::ALL {
            for a3 in Q4Axis::ALL {
                let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
                let mut trace = CommitTrace::new();
                let s1 = node.step_edge(adm, a1, LocalContrast::Pos, &mut trace);
                let s2 = node.step_edge(adm, a2, LocalContrast::Pos, &mut trace);
                let sh = node.step_hinge(adm, HingeZero, &mut trace);
                let s3 = node.step_edge(adm, a3, LocalContrast::Neg, &mut trace);
                if s1 == StepOutcome::Committed
                    && s2 == StepOutcome::Committed
                    && sh == StepOutcome::Committed
                    && s3 == StepOutcome::Committed
                {
                    leg3_total += 1;
                    if node.vertex == Q4Vertex::ORIGIN {
                        leg3_returns += 1;
                    }
                }
            }
        }
    }

    let mut dwell_m_certified = [false; 4];
    let mut dwell_m2_collapsed_slots = 0u16;
    for m in 0..4usize {
        let mut node = BlindNode::blank(ScopeId::ROOT, OctalAnchor::ROOT);
        let mut trace = CommitTrace::new();
        node.step_edge(adm, Q4Axis::E1, LocalContrast::Pos, &mut trace);
        node.step_hinge(adm, HingeZero, &mut trace);
        for _ in 0..m {
            node.step_dwell(adm, DwellZero, &mut trace);
        }
        node.step_edge(adm, Q4Axis::E1, LocalContrast::Neg, &mut trace);
        if m == 2 {
            dwell_m2_collapsed_slots = node.carrier.ledger_counts().dwell;
        }
        dwell_m_certified[m] =
            certify_minimal_closure(&trace).is_some_and(|w| w.dwell_m == m && w.rd == 3 + m);
    }

    Q4LegAudit {
        leg1_total,
        leg1_returns,
        leg2_total,
        leg2_returns,
        leg2_naive_reentries,
        leg3_total,
        leg3_returns,
        dwell_m_certified,
        dwell_m2_collapsed_slots,
    }
}

/// Committed closure belonging to a lineage (`is_origin == true` for `C_{i,0}` only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineageClosure {
    pub lineage_id: u32,
    pub cut: i64,
    pub is_origin: bool,
    pub rd: usize,
}

/// Exact `delta_bip` over a strictly typed `HalfOpenWindow (u, v]` subtracting
/// global origin `C_{i,0}` strictly ONCE per lineage (never double-subtracted
/// across adjacent sub-windows). Input is the committed order of one bound
/// stream per lineage. A local lineage can complete at most once at a cut.
/// A copy of any already observed commitment cannot advance this frontier.
pub fn delta_bip_window(
    closures: &[LineageClosure],
    lineage_id: u32,
    win: HalfOpenWindow,
) -> usize {
    let mut latest = None;
    let mut count = 0usize;
    for c in closures {
        if c.lineage_id != lineage_id || latest.is_some_and(|k| c.cut <= k) {
            continue;
        }
        latest = Some(c.cut);
        if !c.is_origin && win.contains(c.cut) {
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhaustive_q4_legs_dwell_parity_and_monon_classification() {
        let audit = audit_q4_exhaustive_legs_on_boundary(&BoundaryAdmissibility::UNIFORM_OPEN);
        assert_eq!(audit.leg1_total, 4);
        assert_eq!(audit.leg1_returns, 0);
        assert_eq!(audit.leg2_total, 16);
        assert_eq!(audit.leg2_returns, 4);
        assert_eq!(audit.leg2_naive_reentries, 16);
        assert_eq!(audit.leg3_total, 64);
        assert_eq!(audit.leg3_returns, 0);
        assert_eq!(audit.dwell_m_certified, [true; 4]);
        // Live xxxxx... is x collapses m=2 into 1 carrier dwell slot while certifying m=2!
        assert_eq!(audit.dwell_m2_collapsed_slots, 1);

        let monon_c =
            OrderedCarrier::from_slice(&[CarrierAtom::POS, CarrierAtom::HINGE, CarrierAtom::NEG])
                .unwrap();
        assert_eq!(classify_motif(&monon_c, true, 0), MotifName::Monon);
        let open_edge = OrderedCarrier::from_slice(&[CarrierAtom::POS]).unwrap();
        assert_eq!(classify_motif(&open_edge, false, 0), MotifName::OpenEdge);
        assert_ne!(classify_motif(&open_edge, false, 0), MotifName::Monon);
    }

    #[test]
    fn counts_cannot_supply_hinge_order_or_replace_committed_dwell() {
        let [a, b, h, d] = [
            CarrierAtom::POS,
            CarrierAtom::NEG,
            CarrierAtom::HINGE,
            CarrierAtom::DWELL,
        ];
        let classify = |atoms: &[CarrierAtom], m| {
            classify_motif(&OrderedCarrier::from_slice(atoms).unwrap(), true, m)
        };
        for atoms in [[h, a, b], [a, b, h], [a, d, b], [a, h, a]] {
            assert_ne!(classify(&atoms, 0), MotifName::Monon);
        }
        assert_ne!(classify(&[a, d, h, b], 1), MotifName::Monon);
        assert_ne!(classify(&[a, h, d, b], 0), MotifName::Monon);
        assert_ne!(classify(&[a, h, b], 1), MotifName::Monon);
        assert_eq!(classify(&[b, h, d, a], 257), MotifName::Monon);
        assert_eq!(classify(&[b, h, d, d, d, a], 3), MotifName::Monon);

        // Refused dwell consumes no cut and cannot certify a requested m > 0.
        let masked = BoundaryAdmissibility {
            adm_dwell: 0,
            ..BoundaryAdmissibility::UNIFORM_OPEN
        };
        assert_eq!(
            audit_q4_exhaustive_legs_on_boundary(&masked).dwell_m_certified,
            [true, false, false, false]
        );
    }

    #[test]
    fn extract_lineage_closures_and_single_origin_delta_bip() {
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;
        let mut node = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(1));
        let mut trace = CommitTrace::new();
        // Cycle 0 (origin C_{1,0}, commits at cut 3)
        node.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut trace);
        node.step_hinge(&adm, HingeZero, &mut trace);
        node.step_edge(&adm, Q4Axis::E1, LocalContrast::Neg, &mut trace);
        // Cycle 1 (return 1, commits at cut 6)
        node.step_edge(&adm, Q4Axis::E2, LocalContrast::Pos, &mut trace);
        node.step_hinge(&adm, HingeZero, &mut trace);
        node.step_edge(&adm, Q4Axis::E2, LocalContrast::Neg, &mut trace);
        // Cycle 2 (return 2 with m=2 dwell, commits at cut 11)
        node.step_edge(&adm, Q4Axis::E3, LocalContrast::Pos, &mut trace);
        node.step_hinge(&adm, HingeZero, &mut trace);
        node.step_dwell(&adm, DwellZero, &mut trace);
        node.step_dwell(&adm, DwellZero, &mut trace);
        node.step_edge(&adm, Q4Axis::E3, LocalContrast::Neg, &mut trace);

        let closures = extract_lineage_closures(&trace, 1);
        assert_eq!(closures.len(), 3);
        assert!(closures[0].is_origin);
        assert!(!closures[1].is_origin);
        assert!(!closures[2].is_origin);

        let full = HalfOpenWindow::new(0, 12).unwrap();
        let w1 = HalfOpenWindow::new(0, 7).unwrap();
        let w2 = HalfOpenWindow::new(7, 12).unwrap();
        assert_eq!(delta_bip_window(&closures, 1, full), 2);
        let replay = [closures.clone(), closures.clone()].concat();
        assert_eq!(delta_bip_window(&replay, 1, full), 2);
        assert_eq!(
            delta_bip_window(&replay, 1, HalfOpenWindow::new(6, 11).unwrap()),
            1
        );
        assert_eq!(
            delta_bip_window(&closures, 1, w1) + delta_bip_window(&closures, 1, w2),
            delta_bip_window(&closures, 1, full)
        );
    }
}
