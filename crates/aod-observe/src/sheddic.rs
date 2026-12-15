//! Read-only `SheddicPath` partition audit and multi-scale `Fold↑` Monon / `Expose↓`
//! zoom verification (`aod-observe`).

use afc_core::{BlindNode, CommitTrace, FoldedEnvelope, OctalAnchor, OrderedCarrier, ScopeId};
use ao_runtime::{RebalanceSessionReport, StreamingWorkloadReport};

use crate::closure::{certify_minimal_closure, classify_motif, MotifName};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheddicAuditReport {
    pub cuts_audited: usize,
    pub total_x_endo: i128,
    pub total_x_exo: i128,
    pub total_x_redir: i128,
    pub total_x_open: i128,
    pub all_partitions_exact: bool,
    pub overhang_carried_forward: bool,
    pub flow_shifted_k_plus_1: bool,
    pub lifted_envelopes_valid: usize,
    pub backpressure_stalls: u64,
    pub not_self_leaks: usize,
}

/// Audit a continuous boundary-hit rebalancing session strictly post-commit.
pub fn audit_sheddic_session(report: &RebalanceSessionReport) -> SheddicAuditReport {
    let mut total_x_endo = 0i128;
    let mut total_x_exo = 0i128;
    let mut total_x_redir = 0i128;
    let mut total_x_open = 0i128;
    let mut all_partitions_exact = report.all_conserved;

    for c in &report.cuts {
        total_x_endo += c.shed_path.x_endo;
        total_x_exo += c.shed_path.x_exo;
        total_x_redir += c.shed_path.x_redir;
        total_x_open += c.shed_path.x_open;
        if c.shed_path.total() != c.x_shedding {
            all_partitions_exact = false;
        }
    }

    let lifted_envelopes_valid = report
        .lifted_envelopes
        .iter()
        .filter(|e| e.verify_integrity())
        .count();

    SheddicAuditReport {
        cuts_audited: report.cuts.len(),
        total_x_endo,
        total_x_exo,
        total_x_redir,
        total_x_open,
        all_partitions_exact: all_partitions_exact
            && lifted_envelopes_valid == report.lifted_envelopes.len(),
        overhang_carried_forward: report.overhang_carried_forward,
        flow_shifted_k_plus_1: report.flow_rebalanced_at_k_plus_1,
        lifted_envelopes_valid,
        backpressure_stalls: report.spsc_backpressure_stalls,
        not_self_leaks: report.not_self_leaks,
    }
}

/// Multi-scale `Fold↑` outer heartbeat & lossless `Expose↓` zoom verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MononZoomReport {
    pub outer_envelope_valid: bool,
    pub outer_closure_certified: bool,
    pub outer_beat_motif: MotifName,
    pub exposed_inner_matches_exact: bool,
    pub inner_hinges_recovered: u16,
    pub inner_carrier_len: usize,
}

/// Verify an outer-octave beat strictly by running `certify_minimal_closure` + `classify_motif`
/// on the actual outer-octave carrier and committed `outer_trace` (never hardcoding `Monon`),
/// while unpacking `inner_envelope` via `Expose↓` to verify exact inner carrier recovery.
pub fn audit_monon_zoom(
    inner_envelope: &FoldedEnvelope,
    outer_carrier: &OrderedCarrier,
    outer_trace: &CommitTrace,
    expected_inner_carrier: &OrderedCarrier,
) -> MononZoomReport {
    let valid = inner_envelope.verify_integrity();
    let outer_closure = certify_minimal_closure(outer_trace);
    let outer_dwell_m = outer_closure.map(|c| c.dwell_m).unwrap_or(0);
    let outer_beat_motif = classify_motif(outer_carrier, outer_closure.is_some(), outer_dwell_m);

    let mut probe = BlindNode::blank(ScopeId::new(99), OctalAnchor::new(99));
    let mut trace = CommitTrace::new();
    let exposed = probe.expose_down(inner_envelope, &mut trace);
    let matches = exposed.as_ref() == Some(expected_inner_carrier);
    let hinges = exposed.map(|c| c.ledger_counts().hinge).unwrap_or(0);
    let len = exposed.map(|c| c.len()).unwrap_or(0);

    MononZoomReport {
        outer_envelope_valid: valid,
        outer_closure_certified: outer_closure.is_some(),
        outer_beat_motif,
        exposed_inner_matches_exact: valid && matches,
        inner_hinges_recovered: hinges,
        inner_carrier_len: len,
    }
}

/// Read-only audit of a streaming curling-loop collision workload across `/observe/*` toggle controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamingSheddicAudit {
    pub sheddic: SheddicAuditReport,
    pub zoom_open: MononZoomReport,
    pub zoom_closed_motif: MotifName,
    pub digest_on: u64,
    pub digest_off: u64,
    pub digest_swap: u64,
    pub v04_observe_invariant: bool,
    pub observe_lines_on: usize,
    pub observe_lines_off: usize,
    pub impact_deliveries_open: u32,
    pub impact_deliveries_closed: u32,
}

/// Audit a streaming curling-loop collision workload (`on`, `off`, `swap`, and `adm = 0` negative control).
pub fn audit_streaming_sheddic_workload(
    on: &StreamingWorkloadReport,
    off: &StreamingWorkloadReport,
    swap: &StreamingWorkloadReport,
    closed: &StreamingWorkloadReport,
) -> StreamingSheddicAudit {
    let sheddic = audit_sheddic_session(&on.rebalance);
    let zoom_open = audit_monon_zoom(
        &on.last_inner_envelope,
        &on.outer_carrier,
        &on.outer_trace,
        &on.last_inner_carrier,
    );
    let zoom_closed = audit_monon_zoom(
        &closed.last_inner_envelope,
        &closed.outer_carrier,
        &closed.outer_trace,
        &closed.last_inner_carrier,
    );
    let v04_observe_invariant = on.producer_digest == off.producer_digest
        && on.producer_digest == swap.producer_digest
        && on.observe_lines_written > 0
        && off.observe_lines_written == 0;

    StreamingSheddicAudit {
        sheddic,
        zoom_open,
        zoom_closed_motif: zoom_closed.outer_beat_motif,
        digest_on: on.producer_digest,
        digest_off: off.producer_digest,
        digest_swap: swap.producer_digest,
        v04_observe_invariant,
        observe_lines_on: on.observe_lines_written,
        observe_lines_off: off.observe_lines_written,
        impact_deliveries_open: on.impact_deliveries_total,
        impact_deliveries_closed: closed.impact_deliveries_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use afc_core::{BoundaryAdmissibility, HingeZero, LocalContrast, Q4Axis};

    #[test]
    fn falsifier_f3b_audit_monon_zoom_derives_motif_and_rejects_open_outer_trace() {
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;
        let mut inner = BlindNode::blank(ScopeId::new(91), OctalAnchor::new(910));
        let mut inner_tr = CommitTrace::new();
        for _ in 0..2 {
            inner.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut inner_tr);
            inner.step_hinge(&adm, HingeZero, &mut inner_tr);
            inner.step_edge(&adm, Q4Axis::E1, LocalContrast::Neg, &mut inner_tr);
        }
        let expected_inner = inner.carrier;
        let inner_env = inner.fold_up(&mut inner_tr).unwrap();

        // Closed outer beat => classifies genuinely as Monon
        let mut outer_closed = BlindNode::blank(ScopeId::new(90), OctalAnchor::new(900));
        let mut outer_closed_tr = CommitTrace::new();
        outer_closed.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut outer_closed_tr);
        outer_closed.step_hinge(&adm, HingeZero, &mut outer_closed_tr);
        outer_closed.step_edge(&adm, Q4Axis::E1, LocalContrast::Neg, &mut outer_closed_tr);
        let closed_rep = audit_monon_zoom(
            &inner_env,
            &outer_closed.carrier,
            &outer_closed_tr,
            &expected_inner,
        );
        assert!(closed_rep.outer_closure_certified);
        assert_eq!(closed_rep.outer_beat_motif, MotifName::Monon);
        assert!(closed_rep.exposed_inner_matches_exact);

        // F3(b) negative control: open/unclosed outer trace MUST classify != MotifName::Monon
        let mut outer_open = BlindNode::blank(ScopeId::new(90), OctalAnchor::new(900));
        let mut outer_open_tr = CommitTrace::new();
        outer_open.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut outer_open_tr);
        let open_rep = audit_monon_zoom(
            &inner_env,
            &outer_open.carrier,
            &outer_open_tr,
            &expected_inner,
        );
        assert!(!open_rep.outer_closure_certified);
        assert_ne!(open_rep.outer_beat_motif, MotifName::Monon);
        assert_eq!(open_rep.outer_beat_motif, MotifName::OpenEdge);
    }
}
