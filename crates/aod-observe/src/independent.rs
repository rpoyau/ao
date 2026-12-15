//! Strictly independent projection evaluators (Stage A1 Static Review & PERF-01 Fold-In).
//!
//! Three independent projections consume the SAME parsed `ao_tiny::Program` IR directly
//! while sharing ZERO evaluation helpers:
//! 1. Blind Core Projection (`afc_core::BlindNode` + `BoundaryAdmissibility`)
//! 2. Algebraic Word Projection (pure Z_2^4 XOR + balanced-ternary carrier word algebra)
//! 3. Emergent Markov Quotient Projection (64-state directed `(v, e_in)` radial operator)
//!
//! Also verifies mixed input classes `(+1, +1)`, `(+1, -1)`, `0_H`, and `0_D` across
//! independent paths so opposite-sign branch asymmetry (PERF-01) can never hide.

use std::collections::HashMap;

use afc_core::{
    BlindNode, BoundaryAdmissibility, CommitTrace, DwellZero, HingeZero, LocalContrast,
    OctalAnchor, Q4Vertex, ScopeId, StepOutcome,
};
use ao_tiny::ast::{AdmTarget, Program, Stmt, WalkStep};

use crate::markov::audit_emergent_markov_q4;
use crate::rational::Rational;

/// Summary of one walk evaluated by a single independent projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkProjectionSummary {
    pub walk_name: String,
    pub end_vertex_bits: u8,
    pub returned_to_origin: bool,
    pub net_contrast: i32,
    pub active_edges: usize,
    pub hinges: usize,
    pub effective_dwells: usize,
}

/// Result of exercising one PERF-01 mixed input class across Blind Core vs. Algebraic projections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixedClassResult {
    pub label: String,
    pub core_net: i32,
    pub alg_net: i32,
    pub core_end_bits: u8,
    pub alg_end_bits: u8,
    pub exact_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndependentProjectionReport {
    pub walks_compared: usize,
    pub core_eq_algebraic: bool,
    pub markov_tv: Rational,
    pub markov_lumpable: bool,
    pub mixed_classes: Vec<MixedClassResult>,
    pub all_mixed_agree: bool,
}

/// Independent Projection 1: Blind Core execution directly on parsed `Program` IR.
/// Uses `afc_core::BlindNode` and `BoundaryAdmissibility` exclusively.
pub fn eval_blind_core_projection(program: &Program) -> Vec<WalkProjectionSummary> {
    let mut results = Vec::new();
    for scope in &program.scopes {
        let mut bounds: HashMap<String, BoundaryAdmissibility> = HashMap::new();
        for stmt in &scope.stmts {
            if let Stmt::Boundary(b) = stmt {
                let mut adm = BoundaryAdmissibility::UNIFORM_OPEN;
                for e in &b.entries {
                    if !e.is_weight {
                        let bit = u8::from(e.value != 0);
                        match &e.target {
                            AdmTarget::Axis(ax) => adm.adm_e4[ax.index()] = bit,
                            AdmTarget::Hinge => adm.adm_hinge = bit,
                            AdmTarget::Dwell => adm.adm_dwell = bit,
                            _ => {}
                        }
                    }
                }
                bounds.insert(b.name.clone(), adm);
            }
        }
        for stmt in &scope.stmts {
            if let Stmt::Walk(w) = stmt {
                let adm = bounds
                    .get(&w.boundary)
                    .copied()
                    .unwrap_or(BoundaryAdmissibility::UNIFORM_OPEN);
                let mut node = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(1));
                let mut trace = CommitTrace::new();
                let mut effective_dwells = 0usize;
                let mut last_env = None;
                for step in &w.steps {
                    match *step {
                        WalkStep::Edge { contrast, axis } => {
                            let _ = node.step_edge(&adm, axis, contrast, &mut trace);
                        }
                        WalkStep::Hinge => {
                            let _ = node.step_hinge(&adm, HingeZero, &mut trace);
                        }
                        WalkStep::Dwell => {
                            if node.step_dwell(&adm, DwellZero, &mut trace) == StepOutcome::Committed
                            {
                                effective_dwells += 1;
                            }
                        }
                        WalkStep::FoldUp => {
                            last_env = node.fold_up(&mut trace);
                        }
                        WalkStep::ExposeDown => {
                            if let Some(ref env) = last_env {
                                let _ = node.expose_down(env, &mut trace);
                            }
                        }
                    }
                }
                let counts = node.carrier.ledger_counts();
                results.push(WalkProjectionSummary {
                    walk_name: w.name.clone(),
                    end_vertex_bits: node.vertex.bits(),
                    returned_to_origin: node.vertex == Q4Vertex::ORIGIN,
                    net_contrast: counts.net_balance(),
                    active_edges: counts.active_total() as usize,
                    hinges: counts.hinge as usize,
                    effective_dwells,
                });
            }
        }
    }
    results
}

/// Independent Projection 2: Pure Algebraic Word Reduction directly on parsed `Program` IR.
/// Zero calls to `BlindNode`, `CommitTrace`, or `BoundaryAdmissibility` structs.
pub fn eval_algebraic_projection(program: &Program) -> Vec<WalkProjectionSummary> {
    let mut results = Vec::new();
    for scope in &program.scopes {
        // Pure raw admissibility maps built directly from AST entries
        let mut e4_mask: HashMap<String, [bool; 4]> = HashMap::new();
        let mut h_ok: HashMap<String, bool> = HashMap::new();
        let mut d_ok: HashMap<String, bool> = HashMap::new();
        for stmt in &scope.stmts {
            if let Stmt::Boundary(b) = stmt {
                let mut m = [true; 4];
                let mut ho = true;
                let mut do_ = true;
                for e in &b.entries {
                    if !e.is_weight {
                        let open = e.value != 0;
                        match &e.target {
                            AdmTarget::Axis(ax) => m[ax.index()] = open,
                            AdmTarget::Hinge => ho = open,
                            AdmTarget::Dwell => do_ = open,
                            _ => {}
                        }
                    }
                }
                e4_mask.insert(b.name.clone(), m);
                h_ok.insert(b.name.clone(), ho);
                d_ok.insert(b.name.clone(), do_);
            }
        }
        for stmt in &scope.stmts {
            if let Stmt::Walk(w) = stmt {
                let m = e4_mask.get(&w.boundary).copied().unwrap_or([true; 4]);
                let ho = h_ok.get(&w.boundary).copied().unwrap_or(true);
                let do_ = d_ok.get(&w.boundary).copied().unwrap_or(true);

                // Algebraic Z_2^4 XOR vector + free contrast sum
                let mut xor_bits: u8 = 0;
                let mut net: i32 = 0;
                let mut active: usize = 0;
                let mut hinges: usize = 0;
                let mut dwells: usize = 0;
                for step in &w.steps {
                    match *step {
                        WalkStep::Edge { contrast, axis } => {
                            if m[axis.index()] {
                                xor_bits ^= 1u8 << (axis.index() as u8);
                                net += match contrast {
                                    LocalContrast::Pos => 1,
                                    LocalContrast::Neg => -1,
                                };
                                active += 1;
                            }
                        }
                        WalkStep::Hinge => {
                            if ho {
                                hinges += 1;
                            }
                        }
                        WalkStep::Dwell => {
                            if do_ {
                                dwells += 1;
                            }
                        }
                        WalkStep::FoldUp | WalkStep::ExposeDown => {}
                    }
                }
                results.push(WalkProjectionSummary {
                    walk_name: w.name.clone(),
                    end_vertex_bits: xor_bits,
                    returned_to_origin: xor_bits == 0,
                    net_contrast: net,
                    active_edges: active,
                    hinges,
                    effective_dwells: dwells,
                });
            }
        }
    }
    results
}

/// Independent Projection 3: Emergent Cross-Octave Q4 Markov Quotient directly from 64-state directed operator.
pub fn eval_markov_projection(steps: usize) -> (Rational, bool) {
    let mk = audit_emergent_markov_q4(steps);
    (mk.tv_distance, mk.lumpable_exact)
}

/// Compare Blind Core, Algebraic, and Emergent Markov projections independently on `program`,
/// plus exercise all four PERF-01 mixed input classes `(+1,+1)`, `(+1,-1)`, `0_H`, `0_D`.
pub fn compare_independent_projections(
    program: &Program,
    markov_steps: usize,
) -> IndependentProjectionReport {
    let core_res = eval_blind_core_projection(program);
    let alg_res = eval_algebraic_projection(program);
    let core_eq_algebraic = core_res == alg_res && !core_res.is_empty();
    let (markov_tv, markov_lumpable) = eval_markov_projection(markov_steps);

    // Check explicit mixed-input classes if present in walks (or run over parsed mixed walks)
    let mut mixed_classes = Vec::new();
    for (c, a) in core_res.iter().zip(alg_res.iter()) {
        if c.walk_name.starts_with("mix_") {
            mixed_classes.push(MixedClassResult {
                label: c.walk_name.clone(),
                core_net: c.net_contrast,
                alg_net: a.net_contrast,
                core_end_bits: c.end_vertex_bits,
                alg_end_bits: a.end_vertex_bits,
                exact_match: c == a,
            });
        }
    }
    let all_mixed_agree = mixed_classes.iter().all(|m| m.exact_match);

    IndependentProjectionReport {
        walks_compared: core_res.len(),
        core_eq_algebraic,
        markov_tv,
        markov_lumpable,
        mixed_classes,
        all_mixed_agree,
    }
}

/// Pure mathematical (Projection 1 of Tri-Projection Equivalence) evaluator for the 5 mixed
/// input classes (`0 = (+1,+1)`, `1 = (+1,-1)`, `2 = 0_H`, `3 = 0_D`, `4 = live_dn02`).
///
/// Shares ZERO evaluation helpers with `afc-core::BlindNode` or `ao-target-x86_64` RX kernels:
/// computes exact canonical 64-bit word digests strictly from closed-form Z_2^4 + balanced-trit
/// + DN02 window-clipping algebra.
pub fn eval_pure_algebraic_class_digest(
    class_id: u64,
    adm_mask: u64,
    dn02_plus: u64,
    dn02_minus: u64,
) -> u64 {
    let e_adm = adm_mask & 1;
    let h_adm = (adm_mask >> 1) & 1;
    let d_adm = (adm_mask >> 2) & 1;
    match class_id {
        // Class 0: (+1,+1) on e1 -> v = 0 ^ e_adm ^ e_adm = 0; carrier = [01, 01] if e_adm=1
        0 => {
            let v = e_adm ^ e_adm;
            let trits = if e_adm == 1 { 0b01_01u64 } else { 0 };
            let len = 2 * e_adm;
            v | (trits << 8) | (len << 48)
        }
        // Class 1: (+1,-1) on e1 -> v = 0; carrier = [01, 10] = 0b10_01 if e_adm=1
        1 => {
            let v = e_adm ^ e_adm;
            let trits = if e_adm == 1 { 0b10_01u64 } else { 0 };
            let len = 2 * e_adm;
            v | (trits << 8) | (len << 48)
        }
        // Class 2: 0_H -> v = 0; carrier = [11] if h_adm=1
        2 => {
            let trits = if h_adm == 1 { 0b11u64 } else { 0 };
            let len = h_adm;
            (trits << 8) | (len << 48)
        }
        // Class 3: 0_D (2 dwells, zero retained trace growth) -> active_dwell_burst = 2*d_adm at <<40
        3 => (2 * d_adm) << 40,
        // Class 4: live DN02 (W=6, P = 3 * min(plus+minus, 6), Q = 3 * max(plus+minus-6, 0))
        4 => {
            let total = dn02_plus + dn02_minus;
            let clipped = total.min(6);
            let p_val = 3 * clipped;
            let q_val = 3 * (total - clipped);
            dn02_plus | (dn02_minus << 8) | (p_val << 16) | (q_val << 24)
        }
        _ => 0,
    }
}

/// Read-only post-commit audit verifying bit-exact equivalence across Safe fused cuts,
/// `LiveChamber` rollover execution, and Tier 0 / Tier 1 / Tier 2 Fused W^X `RX` outputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FusedCutEquivalenceAudit {
    pub programs_checked: usize,
    pub safe_eq_tier0: bool,
    pub safe_eq_tier1: bool,
    pub safe_eq_tier2: bool,
    pub chamber_rollover_matches: bool,
    pub all_exact: bool,
    pub aggregate_digest: u64,
}

pub fn audit_fused_cut_equivalence(
    safe_results: &[afc_core::BlindRegPair],
    tier0_results: &[afc_core::BlindRegPair],
    tier1_results: &[afc_core::BlindRegPair],
    tier2_results: &[afc_core::BlindRegPair],
    chamber_report: &ao_runtime::FusedChamberBatchReport,
    chamber_tier2_final: afc_core::BlindRegPair,
) -> FusedCutEquivalenceAudit {
    let n = safe_results.len();
    let safe_eq_tier0 = n > 0 && tier0_results == safe_results;
    let safe_eq_tier1 = n > 0 && tier1_results == safe_results;
    let safe_eq_tier2 = n > 0 && tier2_results == safe_results;
    let chamber_rollover_matches = chamber_report.chamber_matches_safe_fused
        && chamber_report.rollover_cuts_monotonic
        && chamber_report.all_expose_lossless
        && chamber_report.safe_fused_final_state == chamber_tier2_final
        && chamber_report.chamber_final_vertex_bits == chamber_tier2_final.vertex_bits();

    let mut digest: u64 = 0xcbf29ce484222325;
    for r in safe_results {
        digest ^= r.meta ^ r.carrier;
        digest = digest.wrapping_mul(0x100000001b3);
    }
    digest ^= chamber_tier2_final.meta ^ chamber_tier2_final.carrier;

    FusedCutEquivalenceAudit {
        programs_checked: n,
        safe_eq_tier0,
        safe_eq_tier1,
        safe_eq_tier2,
        chamber_rollover_matches,
        all_exact: safe_eq_tier0 && safe_eq_tier1 && safe_eq_tier2 && chamber_rollover_matches,
        aggregate_digest: digest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ao_tiny::parse_and_check;

    #[test]
    fn independent_projections_agree_on_mixed_inputs() {
        let src = r#"
            scope S_mix: a0 |- (
                boundary B0: { adm(e1; B0) = 1; adm(0_H; B0) = 1; adm(0_D; B0) = 1; };
                walk mix_pp on B0 lineage 1 from 0: +eps@e1 ~> 0_H ~> +eps@e1;
                walk mix_pm on B0 lineage 1 from 0: +eps@e1 ~> 0_H ~> -eps@e1;
                walk mix_0h on B0 lineage 1 from 0: 0_H;
                walk mix_0d on B0 lineage 1 from 0: 0_H ~> 0_D ~> 0_D;
            )
        "#;
        let prog = parse_and_check(src).unwrap();
        let rep = compare_independent_projections(&prog, 4);
        assert!(rep.core_eq_algebraic);
        assert!(rep.all_mixed_agree);
        assert_eq!(rep.mixed_classes.len(), 4);
        assert_eq!(rep.markov_tv, Rational::new(37, 288));
        assert!(rep.markov_lumpable);
    }
}
