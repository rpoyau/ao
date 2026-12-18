#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

//! Stratum 1 Read-Only Post-Commit Observer Suite (`aod-observe`).
//!
//! Strictly read-only, exact `i128` + `Rational(num, den)` arithmetic (zero floats),
//! zero unsafe code, operating exclusively over committed Stratum-0 traces and
//! strictly independent projection evaluators.

pub mod closure;
pub mod construction;
pub mod frg;
pub mod flux;
pub mod independent;
pub mod markov;
pub mod rational;
pub mod rcd;
pub mod sheddic;
pub mod tracker;

pub use closure::{
    audit_q4_exhaustive_legs_on_boundary, certify_minimal_closure, classify_motif,
    delta_bip_window, extract_lineage_closures, ClosureWitness, LineageClosure, MotifName,
    Q4LegAudit,
};
pub use frg::{
    audit_frg_multi_owner, audit_three_way_zero_from_carriers, CompleteState, FrgAuditReport,
    PermitToken, RetainedRelation, SettlementError, SettlementLedger, SettlementReceipt,
    TernaryResidual, ThreeWayZeroReport,
};
pub use independent::{
    audit_fused_cut_equivalence, compare_independent_projections, eval_algebraic_projection,
    eval_blind_core_projection, eval_markov_projection, eval_pure_algebraic_class_digest,
    FusedCutEquivalenceAudit, IndependentProjectionReport, MixedClassResult,
};
pub use markov::{
    audit_emergent_markov_q4, evaluate_hinge_slide, Gate617Witness, HingeSlideProjection,
    MarkovQuotientReport,
};
pub use rational::Rational;
pub use rcd::{
    audit_coupled_rcd_between, audit_mirror_invariance_on_boundary, audit_moving_boundary_stokes,
    audit_stokes_on_region, evaluate_window_clip_from_trace, CoupledRcdReport, DirectionalRcd,
    MirrorInvarianceReport, MovingBoundaryStokesReport, StokesReport, WindowClipReport,
};
pub use sheddic::{
    audit_monon_zoom, audit_sheddic_session, audit_streaming_sheddic_workload, MononZoomReport,
    SheddicAuditReport, StreamingSheddicAudit,
};

/// Extract a strictly typed `HalfOpenWindow` from a parsed `ao_tiny::WindowKind`,
/// rejecting `ClosedWindow` for return beat (`delta-bip`) observers.
pub fn require_return_window(kind: ao_tiny::WindowKind) -> Option<afc_core::HalfOpenWindow> {
    match kind {
        ao_tiny::WindowKind::HalfOpen(hw) => Some(hw),
        ao_tiny::WindowKind::Closed(_) => None,
    }
}
pub mod slit;
