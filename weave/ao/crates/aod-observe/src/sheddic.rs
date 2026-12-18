//! Read-only `SheddicPath` partition audit and multi-scale `Fold↑` Monon / `Expose↓`
//! zoom verification (`aod-observe`).

use afc_core::{BlindNode, CommitTrace, FoldedEnvelope, OctalAnchor, OrderedCarrier, ScopeId};
use ao_runtime::{ArithmeticError, RebalanceSessionReport, StreamingWorkloadReport};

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

/// Direct one-based read into a session. An exo row binds its own exact
/// occurrence and bounded carrier suffix. Another session cannot supply a lift.
#[derive(Debug)]
pub struct Route<'a> {
    pub row: &'a ao_runtime::RebalanceCutRecord,
    pub lift: Option<(&'a ao_runtime::LiftLink, &'a FoldedEnvelope)>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum RouteError {
    MissingCut,
    InvalidPartition,
    InvalidLink,
}

pub fn route_at(report: &RebalanceSessionReport, k: usize) -> Result<Route<'_>, RouteError> {
    use RouteError::*;
    let i = k.checked_sub(1).ok_or(MissingCut)?;
    let row = report.cuts.get(i).ok_or(MissingCut)?;
    let p = row.shed_path;
    let sum = [p.x_endo, p.x_exo, p.x_redir, p.x_open]
        .into_iter()
        .try_fold(
            0_i128,
            |acc, n| if n < 0 { None } else { acc.checked_add(n) },
        );
    if row.cut_k != k || sum != Some(row.x_shedding) || !row.conserved_3a || !row.shed_conserved {
        return Err(InvalidPartition);
    }
    if p.x_exo == 0 {
        if row.lift_index.is_some() || row.lifted_envelope_digest.is_some() {
            return Err(InvalidLink);
        }
        return Ok(Route { row, lift: None });
    }
    let idx = row.lift_index.ok_or(InvalidLink)?;
    let link = report.lift_links.get(idx).ok_or(InvalidLink)?;
    let env = report.lifted_envelopes.get(idx).ok_or(InvalidLink)?;
    if link.source_cut != k
        || link.previous != idx.checked_sub(1)
        || link.fold_cut != env.fold_cut
        || link.start >= env.inner_carrier.len()
        || Some(env.cert_digest) != row.lifted_envelope_digest
        || !env.verify_integrity()
    {
        return Err(InvalidLink);
    }
    if let Some(prev) = link.previous {
        let parent = report.lift_links.get(prev).ok_or(InvalidLink)?;
        let prior = report.lifted_envelopes.get(prev).ok_or(InvalidLink)?;
        if parent.source_cut >= k
            || parent.fold_cut >= link.fold_cut
            || prior.fold_cut != parent.fold_cut
            || (prior.scope, prior.anchor) != (env.scope, env.anchor)
            || (link.start != 0
                && &env.inner_carrier.as_slice()[..link.start] != prior.inner_carrier.as_slice())
        {
            return Err(InvalidLink);
        }
    } else if link.start != 0 {
        return Err(InvalidLink);
    }
    Ok(Route {
        row,
        lift: Some((link, env)),
    })
}

/// Audit a continuous boundary-hit rebalancing session strictly post-commit.
///
/// Panics if a partition or column total exceeds i128. For arbitrary inputs,
/// use [`try_audit_sheddic_session`].
pub fn audit_sheddic_session(report: &RebalanceSessionReport) -> SheddicAuditReport {
    try_audit_sheddic_session(report).expect("Sheddic audit total exceeds i128")
}

/// Each cut can conserve its partition while a multi-cut total exceeds i128.
/// Reject the audit in that case without changing any committed record.
pub fn try_audit_sheddic_session(
    report: &RebalanceSessionReport,
) -> Result<SheddicAuditReport, ArithmeticError> {
    let mut total_x_endo = 0i128;
    let mut total_x_exo = 0i128;
    let mut total_x_redir = 0i128;
    let mut total_x_open = 0i128;
    let mut all_partitions_exact = report.all_conserved && report.stopped.is_none();
    let mut expected_index = 0;

    for (i, c) in report.cuts.iter().enumerate() {
        all_partitions_exact &= route_at(report, i + 1).is_ok();
        if c.shed_path.x_exo > 0 {
            all_partitions_exact &= c.lift_index == Some(expected_index);
            expected_index += 1;
        }
        let mut partition = 0i128;
        for (amount, column) in [
            (c.shed_path.x_endo, &mut total_x_endo),
            (c.shed_path.x_exo, &mut total_x_exo),
            (c.shed_path.x_redir, &mut total_x_redir),
            (c.shed_path.x_open, &mut total_x_open),
        ] {
            *column = column
                .checked_add(amount)
                .ok_or(ArithmeticError::Overflow)?;
            partition = partition
                .checked_add(amount)
                .ok_or(ArithmeticError::Overflow)?;
            all_partitions_exact &= amount >= 0;
        }
        if partition != c.x_shedding {
            all_partitions_exact = false;
        }
    }

    let lifted_envelopes_valid = report
        .lifted_envelopes
        .iter()
        .filter(|e| e.verify_integrity())
        .count();

    Ok(SheddicAuditReport {
        cuts_audited: report.cuts.len(),
        total_x_endo,
        total_x_exo,
        total_x_redir,
        total_x_open,
        all_partitions_exact: all_partitions_exact
            && expected_index == report.lift_links.len()
            && expected_index == report.lifted_envelopes.len()
            && lifted_envelopes_valid == report.lifted_envelopes.len(),
        overhang_carried_forward: report.overhang_carried_forward,
        flow_shifted_k_plus_1: report.flow_rebalanced_at_k_plus_1,
        lifted_envelopes_valid,
        backpressure_stalls: report.spsc_backpressure_stalls,
        not_self_leaks: report.not_self_leaks,
    })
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
///
/// Panics if an audit total exceeds i128. For arbitrary inputs, use
/// [`try_audit_streaming_sheddic_workload`].
pub fn audit_streaming_sheddic_workload(
    on: &StreamingWorkloadReport,
    off: &StreamingWorkloadReport,
    swap: &StreamingWorkloadReport,
    closed: &StreamingWorkloadReport,
) -> StreamingSheddicAudit {
    try_audit_streaming_sheddic_workload(on, off, swap, closed)
        .expect("Streaming Sheddic audit total exceeds i128")
}

/// Propagate a failed read of the session totals through the streaming audit.
pub fn try_audit_streaming_sheddic_workload(
    on: &StreamingWorkloadReport,
    off: &StreamingWorkloadReport,
    swap: &StreamingWorkloadReport,
    closed: &StreamingWorkloadReport,
) -> Result<StreamingSheddicAudit, ArithmeticError> {
    let sheddic = try_audit_sheddic_session(&on.rebalance)?;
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

    Ok(StreamingSheddicAudit {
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use afc_core::{BoundaryAdmissibility, HingeZero, LocalContrast, Q4Axis};

    #[test]
    fn ordinal_beats_a_reused_digest() {
        let cfg = ao_runtime::RebalanceConfig {
            window_width: 6,
            c_close: 12,
            endo_cap: 2,
            redir_cap: 2,
            between_adm: 1,
            gain_g: 2,
            period_p: 1,
            ring_capacity: 2,
        };
        let mut r = ao_runtime::run_rebalance_session(cfg, &[6; 24], 0);
        for k in 1..=24 {
            assert_eq!(route_at(&r, k).unwrap().lift.unwrap().0.source_cut, k)
        }
        assert_eq!(route_at(&r, 25).unwrap_err(), RouteError::MissingCut);
        r.cuts[22].lift_index = r.cuts[21].lift_index;
        r.cuts[22].lifted_envelope_digest = r.cuts[21].lifted_envelope_digest;
        assert_eq!(route_at(&r, 23).unwrap_err(), RouteError::InvalidLink);
        assert!(!try_audit_sheddic_session(&r).unwrap().all_partitions_exact);
    }

    #[test]
    fn conserved_cuts_can_exceed_a_sheddic_audit_column() {
        let width = i128::MAX / 3;
        let cfg = ao_runtime::RebalanceConfig {
            window_width: width,
            c_close: 0,
            endo_cap: i128::MAX,
            redir_cap: 0,
            between_adm: 0,
            gain_g: 0,
            period_p: 1,
            ring_capacity: 1,
        };
        let mut session = ao_runtime::run_rebalance_session(cfg, &[width, width], 0);
        assert!(session.all_conserved);
        assert_eq!(session.cuts.len(), 2);
        assert_eq!(
            try_audit_sheddic_session(&session),
            Err(ArithmeticError::Overflow)
        );

        session.cuts.truncate(1);
        let single = try_audit_sheddic_session(&session).unwrap();
        assert!(single.all_partitions_exact);
        assert_eq!(single.total_x_endo, 3 * width);

        // An invalid supplied row can overflow even with a single cut.
        session.cuts[0].shed_path.x_exo = 2;
        assert_eq!(
            try_audit_sheddic_session(&session),
            Err(ArithmeticError::Overflow)
        );
    }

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
