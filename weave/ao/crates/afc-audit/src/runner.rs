//! Real `.ao` fixture executor bridging `ao-tiny -> afc-core -> aod-observe`.
//!
//! Executes EVERY declared owner, boundary, carrier, walk, Fold↑/Expose↓,
//! `between` link, trace-derived `settle`, write-only `observe` sink, and
//! every `?` / `!` query directly from parsed `.ao` IR. Zero hardcoded bypasses.

use std::collections::{HashMap, HashSet};

use afc_core::{
    adm_mask_from_boundary, dn02_clip_word_safe, encode_reg_step_op, fused_dn02_batch_safe,
    step_fused_cut_and_dn02_safe, step_fused_cut_safe, step_state_word_safe, BetweenChannel,
    BetweenError, BlindNode, BlindRegPair, BoundaryAdmissibility, BoundaryRole, CommitKind,
    CommitTrace, CommittedCell, DpsArena, DpsError, DwellZero, GradedQ4Cell, GradedQ4Route,
    HalfOpenWindow, HingeZero, IncomingEdge, LocalContrast, OctalAnchor, OctaveRank,
    OrderedCarrier, Q4Axis, ScopeId, SelfOwner, StepOutcome, T3bMaskOverlay, T3bTrie,
    TurnstileEvent, REG_STEP_DWELL, REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
};
use ao_runtime::{
    respool_adapter_frames_with_permit, respool_bytes_with_permit, run_continuous_rollover_session,
    run_deterministic_cut_epoch_mesh, run_fused_cut_chamber_batch,
    run_live_physical_asymmetric_mesh, run_rebalance_session, run_streaming_collision_workload,
    unspool_bytes_to_adapter_frames, unspool_bytes_to_carriers, ContinuousRolloverReport,
    DeterministicEpochMeshReport, ExactFrac, FlatMeshPacket, InterposedContainmentShell,
    LiveChamber, LiveCycleSnapshot, LivePhysicalMeshReport, NamespaceError, RebalanceConfig,
    RuntimePermit,
};
use ao_target_x86_64::{
    allowed_cpus_list, emit_dn02_clip_kernel_bytes, emit_fused_cut_dn02_kernel_bytes,
    emit_trit_ledger_popcnt_bytes, online_cpu_count, pin_current_thread_to_cpu,
    run_confined_rx_verification, run_four_closed_loop_profiles, run_heterogeneous_per_core_jit,
    run_landlock_ruleset_verification, run_live_hw_tier0_closed_loop, sample_rapl_delta_passive,
    verify_fused_tier_machine_code, verify_machine_code, verify_tier_machine_code,
    ConfinementReport, FourProfileLearningReport, FusedTierKernelBundle,
    HeterogeneousPerCoreJitReport, HwCtlThresholds, JitError, JitTier, LandlockReport,
    LiveHwLoopReport, RaplDeltaReport, TierKernelBundle, TritLedgerRxKernel, TritRegisterWord,
    WxMapsProof,
};
use ao_tiny::ast::{
    AdmTarget, BareMetalProbeDecl, BoundaryDecl, CtlDecl, CurlLoopDecl, FieldValue, FrgLinkDecl,
    FusedCutDecl, HwJitDecl, InjectDecl, LiveHwLoopDecl, MulticoreMeshDecl, QueryDecl,
    RebalanceDecl, ScopeDecl, Stmt, UnspoolDecl, WalkDecl, WalkStep, WindowKind,
};
use ao_tiny::{parse_and_check, AoError, ErrorCode, Program, Span};
use aod_observe::sheddic::{try_audit_sheddic_session, try_audit_streaming_sheddic_workload};
use aod_observe::{
    audit_coupled_rcd_between, audit_emergent_markov_q4, audit_frg_multi_owner,
    audit_fused_cut_equivalence, audit_mirror_invariance_on_boundary, audit_monon_zoom,
    audit_moving_boundary_stokes, audit_q4_exhaustive_legs_on_boundary,
    audit_stokes_on_region, audit_three_way_zero_from_carriers,
    certify_minimal_closure, classify_motif, compare_independent_projections, delta_bip_window,
    eval_pure_algebraic_class_digest, evaluate_hinge_slide, evaluate_window_clip_from_trace,
    extract_lineage_closures, ClosureWitness, CoupledRcdReport, FrgAuditReport,
    FusedCutEquivalenceAudit, HingeSlideProjection, IndependentProjectionReport,
    MarkovQuotientReport, MirrorInvarianceReport, MononZoomReport, MotifName,
    MovingBoundaryStokesReport, PermitToken, Q4LegAudit, Rational, SettlementLedger,
    SettlementReceipt, SheddicAuditReport, StokesReport, StreamingSheddicAudit, ThreeWayZeroReport,
    WindowClipReport,
};

/// Real telemetry written into a write-only passive `observe` sink (`V04 = 304`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveRecord {
    pub sink_name: String,
    pub metric: String,
    pub producer_digest: u64,
    pub committed_events: usize,
    pub metric_value: i128,
}

/// Executed curling-loop record from `curl` shorthand declarations.
#[derive(Debug, Clone)]
pub struct ExecutedCurlLoop {
    pub decl: CurlLoopDecl,
    pub node: BlindNode,
    pub trace: CommitTrace,
    pub cycles: usize,
    pub boundary: BoundaryAdmissibility,
}

/// Executed static `respool` round-trip record gated by a linear `RuntimePermit`.
#[derive(Debug, Clone)]
pub struct ExecutedRespool {
    pub original_bytes: Vec<u8>,
    pub carriers: Vec<OrderedCarrier>,
    pub decoded_bytes: Vec<u8>,
    pub permit_issue_id: u64,
    pub unpermitted_rejected: bool,
    pub duplicate_rejected: bool,
}

/// Typed result produced by executing a `?` or `!` declaration from `.ao` source.
#[derive(Debug, Clone)]
pub enum QueryResult {
    Q4Expand(Q4LegAudit),
    CarrierOrder {
        fwd_ne_rev: bool,
        counts_eq: bool,
        net_zero: bool,
        split_ne: bool,
    },
    GradedQ4 {
        grades: [u32; 5],
        euler: i32,
        all_81_bijective: bool,
        roundtrips_486_ok: bool,
        payload_bits: u32,
        min_entropy_bits: u32,
    },
    FoldRoundtrip {
        lossless: bool,
        inner_len: usize,
        dwell_m: u32,
    },
    IndependentProjections(IndependentProjectionReport),
    HingeSlide {
        open_proj: HingeSlideProjection,
        blocked_proj: HingeSlideProjection,
        live_open_dwells: u32,
        live_blocked_dwells: u32,
        live_blocked_steps: u32,
        live_open_branches: usize,
        live_blocked_branches: usize,
        live_open_rd: usize,
        live_blocked_rd: usize,
    },
    MirrorCheck(MirrorInvarianceReport),
    CoupledRcd(CoupledRcdReport),
    Dn02Clip {
        clip_a: WindowClipReport,
        clip_b: WindowClipReport,
    },
    Stokes(StokesReport),
    FrgAudit(FrgAuditReport),
    ThreeWayZero(ThreeWayZeroReport),
    DeltaBip {
        total_closures: usize,
        full_bips: usize,
        left_bips: usize,
        right_bips: usize,
        additive_exact: bool,
    },
    MarkovQuotient(MarkovQuotientReport),
    PermitAudit {
        trace_derived_surplus: i128,
        settled_issue_id: Option<u64>,
        burden_reconciled: bool,
    },
    DpsZeroDwellT3b {
        dwell_burst: u32,
        trace_len_before_burst: usize,
        trace_len_after_burst: usize,
        zero_retained_trace_growth: bool,
        retained_count_after_burst: usize,
        scratch_reset_epoch: u64,
        v05_expired_rejected: bool,
        cross_owner_arena_denied: bool,
        parity_m_0_1_2_3: [bool; 4],
        t3b_stored_dwell_bytes: usize,
        t3b_omitted_dwell_symbols: u64,
        t3b_non_dwell_bytes: usize,
        overlay_mask_and_restore_exact: bool,
    },
    LiveCtlContainment {
        cycles: Vec<LiveCycleSnapshot>,
        cuts_strictly_monotonic: bool,
        epochs_strictly_monotonic: bool,
        observables: Vec<i128>,
        op_e_inplace: i128,
        zero_residue_on_clamp: bool,
        clamped_feed_rejected: bool,
        inner_bypass_denied: bool,
        outer_observe_entries: usize,
        all_expose_lossless: bool,
    },
    SheddicAudit {
        report: SheddicAuditReport,
        spsc_enqueued: u64,
        spsc_dequeued: u64,
        effective_ring_capacity: usize,
        effective_burst: usize,
        cuts_j_next: Vec<ExactFrac>,
        not_self_pre_digest: u64,
        not_self_post_digest: u64,
    },
    MononZoom {
        zoom: MononZoomReport,
        chamber_beat_valid: bool,
        impact_adm: u8,
        impact_deliveries: u32,
        impact_expose_exact: bool,
        left_cycles: usize,
        right_cycles: usize,
        left_dwell_m: u32,
        right_dwell_m: u32,
        respool_len: usize,
        respool_roundtrip_exact: bool,
        unpermitted_respool_rejected: bool,
        duplicate_respool_rejected: bool,
    },
    MovingStokes {
        stokes: MovingBoundaryStokesReport,
        open_adm_link: u8,
        closed_adm_link: u8,
    },
    WxJitTriProjection {
        fwd_word: u64,
        rev_word: u64,
        order_preserved: bool,
        andn_popcnt_matches_safe: bool,
        rx_ledger_matches_safe: bool,
        tri_projection_5_of_5: bool,
        tri_class_digests: Vec<(String, u64, u64, u64, u64, u64)>,
        stateful_sweep_tested: usize,
        stateful_sweep_all_tiers_exact: bool,
        dn02_sweep_tested: usize,
        dn02_sweep_all_tiers_exact: bool,
        tier0_sha256: String,
        tier1_sha256: String,
        tier2_sha256: String,
        all_three_tiers_strict_wx: bool,
    },
    SelfLearningJitTiers {
        profiles: FourProfileLearningReport,
        t0_popcnt_ops: usize,
        t0_vex_ops: usize,
        t1_popcnt_ops: usize,
        t1_vex_ops: usize,
        t2_popcnt_ops: usize,
        t2_vex_ops: usize,
        cross_tier_isa_downgrade_rejected: bool,
        all_three_tiers_strict_wx: bool,
    },
    T3bRadixAndConfinement {
        wx_maps_proof: WxMapsProof,
        poison_syscall_rejected: bool,
        poison_int80_rejected: bool,
        poison_fp_rejected: bool,
        poison_indirect_jmp_rejected: bool,
        confinement: ConfinementReport,
        expected_confined_rx_digest: u64,
        t3b_keys_inserted: usize,
        t3b_all_lookups_exact: bool,
        t3b_max_hops: usize,
        t3b_avg_hops_x100: usize,
        t3b_stored_dwell_bytes: usize,
        t3b_overlay_mask_and_restore_ok: bool,
        adapter_frame_roundtrip_ok: bool,
    },
    ContinuousRollover(ContinuousRolloverReport),
    OctaveTurnstileCollision {
        zoom_open: MononZoomReport,
        zoom_closed: MononZoomReport,
        impact_deliveries_open: u32,
        impact_deliveries_closed: u32,
        impact_expose_exact: bool,
    },
    StreamingSheddic(StreamingSheddicAudit),
    FusedCutWxTiers {
        equivalence: FusedCutEquivalenceAudit,
        dn02_cuts_tested: usize,
        dn02_cuts_all_tiers_exact: bool,
        dn02_batch64_all_tiers_exact: bool,
        oob_ops_len_rejected: bool,
        t0_popcnt_ops: usize,
        t0_vex_ops: usize,
        t1_popcnt_ops: usize,
        t1_vex_ops: usize,
        t2_popcnt_ops: usize,
        t2_vex_ops: usize,
        backward_jumps_verified: usize,
        poison_oob_jump_rejected: bool,
        poison_mid_insn_jump_rejected: bool,
        cross_tier_fused_downgrade_rejected: bool,
        all_three_tiers_strict_wx: bool,
        t0_fused_sha256: String,
        t1_fused_sha256: String,
        t2_fused_sha256: String,
    },
    LiveHwTickClickLoop {
        deterministic_profiles: FourProfileLearningReport,
        live_loop: LiveHwLoopReport,
    },
    BareMetalLandlockRaplProbe {
        seccomp_confinement: ConfinementReport,
        expected_confined_digest: u64,
        landlock: LandlockReport,
        rapl_delta: RaplDeltaReport,
    },
    MulticoreSpscCausal {
        deterministic: DeterministicEpochMeshReport,
        live_physical: LivePhysicalMeshReport,
        online_cpus: usize,
        flat_packet_bytes: usize,
        flat_packet_align: usize,
    },
    PerCoreJitScaling {
        heterogeneous: HeterogeneousPerCoreJitReport,
    },
}

/// Materialized execution artifacts produced solely by executing a parsed `.ao` scope
/// through `afc-core` and inspecting committed traces with `aod-observe`.
#[derive(Debug)]
pub struct ExecutedScope {
    pub name: String,
    pub owners: HashMap<String, (ScopeId, OctalAnchor)>,
    pub boundaries: HashMap<String, BoundaryAdmissibility>,
    pub carriers: HashMap<String, OrderedCarrier>,
    pub frg_links: HashMap<String, FrgLinkDecl>,
    pub walk_nodes: HashMap<String, BlindNode>,
    pub walk_traces: HashMap<String, CommitTrace>,
    pub walk_closures: HashMap<String, Option<ClosureWitness>>,
    pub walk_motifs: HashMap<String, MotifName>,
    pub walk_edge_steps: HashMap<String, Vec<(Q4Axis, LocalContrast)>>,
    pub walk_fold_roundtrip_ok: HashMap<String, bool>,
    pub resonate_offers: Vec<(String, String)>,
    pub causal: Option<(i64, i64, i64)>,
    pub settlement_receipts: Vec<SettlementReceipt>,
    pub passive_observe_log: Vec<ObserveRecord>,
    pub query_results: Vec<(String, QueryResult)>,
}

impl ExecutedScope {
    /// Deterministic producer state digest strictly EXCLUDING passive observe sinks.
    /// Used to verify non-vacuous `digest_on === digest_off === digest_swap` (`V04 = 304`).
    pub fn producer_digest(&self) -> u64 {
        let mut names: Vec<&String> = self.walk_traces.keys().collect();
        names.sort();
        let mut h: u64 = 0xcbf29ce484222325;
        for name in names {
            for b in name.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            let d = self.walk_traces[name].structural_digest();
            h ^= d;
            h = h.wrapping_mul(0x100000001b3);
        }
        for r in &self.settlement_receipts {
            h ^= r.issue_id;
            h = h.wrapping_mul(0x100000001b3);
            h ^= r.charged_burden as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }

    pub fn find_query(&self, op: &str) -> Option<&QueryResult> {
        self.query_results
            .iter()
            .find(|(k, _)| k == op)
            .map(|(_, v)| v)
    }
}

pub fn execute_source(src: &str) -> Result<Vec<ExecutedScope>, AoError> {
    let prog = parse_and_check(src)?;
    try_execute_program(&prog)
}

/// Compatibility entry point for trusted programs known to fit the working buffers.
///
/// # Panics
/// Panics on execution failure. For authored inputs use `try_execute_program`
/// or `execute_source` to return a diagnostic instead.
pub fn execute_program(prog: &Program) -> Vec<ExecutedScope> {
    try_execute_program(prog).expect("program execution failed")
}

/// Fail before exposing any partial scope or classifying an incomplete walk.
pub fn try_execute_program(prog: &Program) -> Result<Vec<ExecutedScope>, AoError> {
    prog.scopes
        .iter()
        .enumerate()
        .map(|(idx, scope)| execute_scope(prog, scope, idx as u32 + 1))
        .collect()
}

fn capacity_error(span: Span, name: &str, operation: impl std::fmt::Display) -> AoError {
    AoError::new(
        "execute",
        ErrorCode::CapacityExhausted,
        span,
        format!("capacity exhausted in '{name}' at {operation}"),
    )
}

fn build_boundary(decl: &BoundaryDecl) -> BoundaryAdmissibility {
    let mut adm = BoundaryAdmissibility::UNIFORM_OPEN;
    for entry in &decl.entries {
        if entry.is_weight {
            let w = entry.value.max(0) as u32;
            match &entry.target {
                AdmTarget::Axis(ax) => adm.weights_e4[ax.index()] = w,
                AdmTarget::PosEps => adm.weight_pos = w,
                AdmTarget::NegEps => adm.weight_neg = w,
                AdmTarget::Dwell => adm.weight_dwell = w,
                AdmTarget::Hinge | AdmTarget::Link(_, _) => {}
            }
        } else {
            let bit = u8::from(entry.value != 0);
            match &entry.target {
                AdmTarget::Axis(ax) => adm.adm_e4[ax.index()] = bit,
                AdmTarget::Hinge => adm.adm_hinge = bit,
                AdmTarget::Dwell => adm.adm_dwell = bit,
                AdmTarget::Link(_, _) => adm.adm_link = bit,
                AdmTarget::PosEps | AdmTarget::NegEps => {}
            }
        }
    }
    adm
}

fn run_curl_loop(
    scope_id: ScopeId,
    anchor: OctalAnchor,
    adm: &BoundaryAdmissibility,
    decl: &CurlLoopDecl,
) -> Result<ExecutedCurlLoop, AoError> {
    let mut owner = SelfOwner::new(scope_id, anchor);
    // Reject an unrepresentable admitted burst before iterating billions of steps.
    if adm.adm_dwell & 1 != 0 && decl.dwell_m > u32::MAX as usize {
        return Err(capacity_error(decl.span, &decl.name, "dwell burst"));
    }
    for cycle in 0..decl.cycles {
        let check = |outcome| {
            if outcome == StepOutcome::CapacityExhausted {
                Err(capacity_error(
                    decl.span,
                    &decl.name,
                    format_args!("cycle {}", cycle + 1),
                ))
            } else {
                Ok(())
            }
        };
        check(
            owner
                .step_edge(scope_id, adm, decl.axis, LocalContrast::Pos)
                .unwrap(),
        )?;
        check(owner.step_hinge(scope_id, adm, HingeZero).unwrap())?;
        for _ in 0..decl.dwell_m {
            check(owner.step_dwell(scope_id, adm, DwellZero).unwrap())?;
        }
        check(
            owner
                .step_edge(scope_id, adm, decl.axis, LocalContrast::Neg)
                .unwrap(),
        )?;
    }
    Ok(ExecutedCurlLoop {
        decl: decl.clone(),
        node: *owner.node(),
        trace: *owner.trace(),
        cycles: decl.cycles,
        boundary: *adm,
    })
}

type WalkExecution = (BlindNode, CommitTrace, Vec<(Q4Axis, LocalContrast)>, bool);

fn run_walk(
    scope_id: ScopeId,
    anchor: OctalAnchor,
    adm: &BoundaryAdmissibility,
    walk: &WalkDecl,
) -> Result<WalkExecution, AoError> {
    let mut owner = SelfOwner::new(scope_id, anchor);
    owner.set_start_cut(scope_id, walk.start_cut).unwrap();
    let mut edge_steps = Vec::new();
    let mut folded_env = None;
    let mut pre_fold_carrier = None;
    let mut fold_roundtrip_ok = true;

    for (index, step) in walk.steps.iter().enumerate() {
        let exhausted = || {
            capacity_error(
                walk.span,
                &walk.name,
                format_args!("step {} ({step:?})", index + 1),
            )
        };
        let outcome = match *step {
            WalkStep::Edge { contrast, axis } => {
                let outcome = owner.step_edge(scope_id, adm, axis, contrast).unwrap();
                if outcome == StepOutcome::Committed {
                    edge_steps.push((axis, contrast));
                }
                outcome
            }
            WalkStep::Hinge => owner.step_hinge(scope_id, adm, HingeZero).unwrap(),
            WalkStep::Dwell => owner.step_dwell(scope_id, adm, DwellZero).unwrap(),
            WalkStep::FoldUp => {
                pre_fold_carrier = Some(owner.node().carrier);
                let pkt = owner
                    .fold_for_between(scope_id, scope_id)
                    .unwrap()
                    .ok_or_else(exhausted)?;
                folded_env = Some(pkt.envelope);
                continue;
            }
            WalkStep::ExposeDown => {
                if let Some(ref env) = folded_env {
                    // Only a previously committed, unmodified local envelope can reach here.
                    let unpacked = owner
                        .expose_envelope(scope_id, env)
                        .unwrap()
                        .ok_or_else(exhausted)?;
                    if Some(unpacked) != pre_fold_carrier {
                        fold_roundtrip_ok = false;
                    }
                } else {
                    fold_roundtrip_ok = false;
                }
                continue;
            }
        };
        if outcome == StepOutcome::CapacityExhausted {
            return Err(exhausted());
        }
    }
    Ok((*owner.node(), *owner.trace(), edge_steps, fold_roundtrip_ok))
}

fn execute_scope(
    program: &Program,
    scope: &ScopeDecl,
    scope_num: u32,
) -> Result<ExecutedScope, AoError> {
    let default_scope = ScopeId::new(scope_num);
    let default_anchor = OctalAnchor::new(scope_num as u64);

    let mut owners: HashMap<String, (ScopeId, OctalAnchor)> = HashMap::new();
    let mut boundaries: HashMap<String, BoundaryAdmissibility> = HashMap::new();
    let mut carriers: HashMap<String, OrderedCarrier> = HashMap::new();
    let mut frg_links: HashMap<String, FrgLinkDecl> = HashMap::new();
    let mut walk_nodes: HashMap<String, BlindNode> = HashMap::new();
    let mut walk_traces: HashMap<String, CommitTrace> = HashMap::new();
    let mut walk_lineages: HashMap<String, u32> = HashMap::new();
    let mut walk_closures: HashMap<String, Option<ClosureWitness>> = HashMap::new();
    let mut walk_motifs: HashMap<String, MotifName> = HashMap::new();
    let mut walk_edge_steps: HashMap<String, Vec<(Q4Axis, LocalContrast)>> = HashMap::new();
    let mut walk_fold_roundtrip_ok: HashMap<String, bool> = HashMap::new();
    let mut resonate_offers: Vec<(String, String)> = Vec::new();
    let mut causal = None;
    let mut permits: HashMap<String, PermitToken> = HashMap::new();
    let mut permit_issue_ids: HashMap<String, u64> = HashMap::new();
    let mut ledger = SettlementLedger::new();
    let mut settlement_receipts: Vec<SettlementReceipt> = Vec::new();
    let mut passive_observe_log: Vec<ObserveRecord> = Vec::new();
    let mut query_results: Vec<(String, QueryResult)> = Vec::new();

    // Task 05 live runtime / Plan 9 mount / rebalance / curling-loop / unspool-respool state
    let mut ctl_decls: Vec<CtlDecl> = Vec::new();
    let mut inject_decls: HashMap<String, InjectDecl> = HashMap::new();
    let mut rebalance_decls: HashMap<String, RebalanceDecl> = HashMap::new();
    let mut curl_loops: HashMap<String, ExecutedCurlLoop> = HashMap::new();
    let mut unspools: HashMap<String, (UnspoolDecl, Vec<u8>, Vec<OrderedCarrier>)> = HashMap::new();
    let mut respools: HashMap<String, ExecutedRespool> = HashMap::new();
    let mut spent_runtime_permits: HashSet<u64> = HashSet::new();
    let mut hw_jits: HashMap<String, HwJitDecl> = HashMap::new();
    let mut fused_cuts: HashMap<String, FusedCutDecl> = HashMap::new();
    let mut live_hw_loops: HashMap<String, LiveHwLoopDecl> = HashMap::new();
    let mut bare_metal_probes: HashMap<String, BareMetalProbeDecl> = HashMap::new();
    let mut multicore_meshes: HashMap<String, MulticoreMeshDecl> = HashMap::new();

    for stmt in &scope.stmts {
        match stmt {
            Stmt::Owner(o) => {
                owners.insert(
                    o.name.clone(),
                    (ScopeId::new(o.scope_id), OctalAnchor::new(o.anchor_id)),
                );
            }
            Stmt::Boundary(b) => {
                boundaries.insert(b.name.clone(), build_boundary(b));
            }
            Stmt::Carrier(c) => {
                let oc = OrderedCarrier::from_slice(&c.atoms)
                    .ok_or_else(|| capacity_error(c.span, &c.name, "carrier declaration"))?;
                carriers.insert(c.name.clone(), oc);
            }
            Stmt::FrgLink(l) => {
                frg_links.insert(l.name.clone(), l.clone());
            }
            Stmt::Walk(w) => {
                let (sid, anc) = w
                    .owner
                    .as_ref()
                    .and_then(|on| owners.get(on).copied())
                    .unwrap_or((default_scope, default_anchor));
                let adm = boundaries
                    .get(&w.boundary)
                    .copied()
                    .unwrap_or(BoundaryAdmissibility::UNIFORM_OPEN);
                let (node, trace, edges, fold_ok) = run_walk(sid, anc, &adm, w)?;
                let closure = certify_minimal_closure(&trace);
                let dwell_m = closure.map(|c| c.dwell_m).unwrap_or(node.last_dwell_m as usize);
                let motif = classify_motif(&node.carrier, closure.is_some(), dwell_m);
                walk_nodes.insert(w.name.clone(), node);
                walk_traces.insert(w.name.clone(), trace);
                walk_lineages.insert(w.name.clone(), w.lineage_id);
                walk_closures.insert(w.name.clone(), closure);
                walk_motifs.insert(w.name.clone(), motif);
                walk_edge_steps.insert(w.name.clone(), edges);
                walk_fold_roundtrip_ok.insert(w.name.clone(), fold_ok);
            }
            Stmt::Resonate(r) => {
                if let Some(target_carrier) = carriers.get(&r.carrier_ref) {
                    for arm in &r.arms {
                        if let Some(pat) = OrderedCarrier::from_slice(&arm.pattern) {
                            if &pat == target_carrier {
                                resonate_offers
                                    .push((r.carrier_ref.clone(), arm.offer_target.clone()));
                                break;
                            }
                        }
                    }
                }
            }
            Stmt::Causal(c) => {
                causal = Some((c.k_contact, c.k_retain, c.k_response));
            }
            Stmt::Permit(p) => {
                let ancestry_digest = 0xA020_0000u64 ^ (p.issue_id << 8) ^ p.lineage;
                permit_issue_ids.insert(p.name.clone(), p.issue_id);
                permits.insert(
                    p.name.clone(),
                    PermitToken {
                        issue_id: p.issue_id,
                        owner: p.owner.clone(),
                        lineage: p.lineage,
                        charged_burden: p.burden as i128,
                        cut: p.cut,
                        ancestry_digest,
                    },
                );
            }
            Stmt::Settle(s) => {
                let derived_surplus: i128 = if let Some(ref clip_walk) = s.from_clip_walk {
                    let trace = walk_traces
                        .get(clip_walk)
                        .expect("settle from_clip_walk must reference an executed walk");
                    let width = s.clip_width.unwrap_or(9) as i128;
                    let grant = s.grant.unwrap_or(18) as i128;
                    evaluate_window_clip_from_trace(trace, width, grant).payable_x_shed
                } else {
                    s.surplus as i128
                };
                if let Some(pname) = &s.permit_name {
                    if let Some(token) = permits.remove(pname) {
                        let receipt = ledger
                            .settle_with_permit(token, &s.packet_name, derived_surplus)
                            .expect("valid linear permit settlement must reconcile trace-derived burden");
                        settlement_receipts.push(receipt);
                    }
                }
            }
            Stmt::Observe(obs) => {
                // Non-vacuous write-only passive sink telemetry (reads committed traces only; never mutates producer!)
                let mut total_events = 0usize;
                let mut total_net = 0i128;
                let mut prod_digest: u64 = 0xcbf29ce484222325;
                let mut names: Vec<&String> = walk_traces.keys().collect();
                names.sort();
                for name in names {
                    let tr = &walk_traces[name];
                    total_events += tr.len();
                    prod_digest ^= tr.structural_digest();
                    prod_digest = prod_digest.wrapping_mul(0x100000001b3);
                    for ev in tr.as_slice() {
                        if ev.kind == CommitKind::EdgeStep {
                            total_net += match ev.atom {
                                afc_core::CarrierAtom::POS => 1,
                                afc_core::CarrierAtom::NEG => -1,
                                _ => 0,
                            };
                        }
                    }
                }
                let metric_value = match obs.source_expr.as_str() {
                    "Phi_D" => total_net,
                    "J_D" => total_net * 100 + (total_events as i128),
                    _ => total_events as i128,
                };
                passive_observe_log.push(ObserveRecord {
                    sink_name: obs.sink_name.clone(),
                    metric: obs.source_expr.clone(),
                    producer_digest: prod_digest,
                    committed_events: total_events,
                    metric_value,
                });
            }
            Stmt::Ctl(c) => {
                ctl_decls.push(c.clone());
            }
            Stmt::Rebalance(r) => {
                rebalance_decls.insert(r.name.clone(), r.clone());
            }
            Stmt::CurlLoop(cl) => {
                let adm = boundaries
                    .get(&cl.boundary)
                    .copied()
                    .unwrap_or(BoundaryAdmissibility::UNIFORM_OPEN);
                let executed = run_curl_loop(default_scope, default_anchor, &adm, cl)?;
                curl_loops.insert(cl.name.clone(), executed);
            }
            Stmt::Unspool(u) => {
                let mut raw = Vec::with_capacity(u.payload_len);
                for idx in 0..u.payload_len {
                    let b = ((u.payload_seed as u64)
                        .wrapping_mul(31)
                        .wrapping_add((idx as u64).wrapping_mul(17))
                        & 0xFF) as u8;
                    raw.push(b);
                }
                let cs = unspool_bytes_to_carriers(&raw);
                unspools.insert(u.name.clone(), (u.clone(), raw, cs));
            }
            Stmt::Respool(rp) => {
                let (_, raw, cs) = unspools
                    .get(&rp.from_unspool)
                    .expect("respool must reference an existing unspool declaration");
                let pname = rp
                    .permit_name
                    .as_ref()
                    .expect("firewall guarantees respool has a permit");
                let tok = permits
                    .remove(pname)
                    .expect("respool permit must be declared and unspent");
                let unpermitted_rejected =
                    respool_bytes_with_permit(cs, None, &mut spent_runtime_permits)
                        == Err(NamespaceError::UnpermittedRespool);
                let owner_scope = owners
                    .get(&tok.owner)
                    .map(|(sid, _)| *sid)
                    .unwrap_or(default_scope);
                let issue_id = tok.issue_id;
                let rt_permit = RuntimePermit {
                    issue_id,
                    owner: owner_scope,
                    authorized_bytes: raw.len(),
                };
                let decoded = respool_bytes_with_permit(cs, Some(rt_permit), &mut spent_runtime_permits)
                    .expect("permitted respool must succeed losslessly");
                let dup_permit = RuntimePermit {
                    issue_id,
                    owner: owner_scope,
                    authorized_bytes: raw.len(),
                };
                let duplicate_rejected =
                    respool_bytes_with_permit(cs, Some(dup_permit), &mut spent_runtime_permits)
                        == Err(NamespaceError::DuplicatePermitSpend(issue_id));
                respools.insert(
                    rp.name.clone(),
                    ExecutedRespool {
                        original_bytes: raw.clone(),
                        carriers: cs.clone(),
                        decoded_bytes: decoded,
                        permit_issue_id: issue_id,
                        unpermitted_rejected,
                        duplicate_rejected,
                    },
                );
            }
            Stmt::Inject(inj) => {
                inject_decls.insert(inj.path.clone(), inj.clone());
            }
            Stmt::HwJit(hw) => {
                hw_jits.insert(hw.name.clone(), hw.clone());
            }
            Stmt::FusedCut(fc) => {
                fused_cuts.insert(fc.name.clone(), fc.clone());
            }
            Stmt::LiveHwLoop(lh) => {
                live_hw_loops.insert(lh.name.clone(), lh.clone());
            }
            Stmt::BareMetalProbe(bm) => {
                bare_metal_probes.insert(bm.name.clone(), bm.clone());
            }
            Stmt::MulticoreMesh(mc) => {
                multicore_meshes.insert(mc.name.clone(), mc.clone());
            }
            Stmt::Query(q) => {
                let res = execute_query(
                    program,
                    q,
                    &owners,
                    &boundaries,
                    &carriers,
                    &frg_links,
                    &walk_nodes,
                    &walk_traces,
                    &walk_lineages,
                    &walk_closures,
                    &walk_edge_steps,
                    &walk_fold_roundtrip_ok,
                    causal,
                    &permit_issue_ids,
                    &settlement_receipts,
                    &ctl_decls,
                    &inject_decls,
                    &rebalance_decls,
                    &curl_loops,
                    &respools,
                    &hw_jits,
                    &fused_cuts,
                    &live_hw_loops,
                    &bare_metal_probes,
                    &multicore_meshes,
                )?;
                query_results.push((q.op.clone(), res));
            }
            Stmt::Window(_)
            | Stmt::AdmitPrefix(_)
            | Stmt::Mount(_)
            | Stmt::RetainRef(_)
            | Stmt::ArenaWrite(_)
            | Stmt::Bypass(_)
            | Stmt::Target(_)
            | Stmt::T3bInsert(_)
            | Stmt::OctaveClose(_)
            | Stmt::CarrierFromCounts(_)
            | Stmt::ElasticMem(_)
            | Stmt::StoreBeat(_) => {}
        }
    }

    Ok(ExecutedScope {
        name: scope.name.clone(),
        owners,
        boundaries,
        carriers,
        frg_links,
        walk_nodes,
        walk_traces,
        walk_closures,
        walk_motifs,
        walk_edge_steps,
        walk_fold_roundtrip_ok,
        resonate_offers,
        causal,
        settlement_receipts,
        passive_observe_log,
        query_results,
    })
}

fn require_complete(
    q: &QueryDecl,
    branch: &str,
    stopped: Option<ao_runtime::StoppedCut>,
) -> Result<(), AoError> {
    if let Some(stop) = stopped {
        return Err(AoError::new(
            "execute",
            ErrorCode::SheddicFailure,
            q.span,
            format!(
                "{} ({branch}) stopped at cut {}: {:?}",
                q.op, stop.cut_k, stop.reason
            ),
        ));
    }
    Ok(())
}

fn checked_audit<T>(
    q: &QueryDecl,
    result: Result<T, ao_runtime::ArithmeticError>,
) -> Result<T, AoError> {
    result.map_err(|reason| {
        AoError::new(
            "execute",
            ErrorCode::SheddicFailure,
            q.span,
            format!("{} audit failed: {reason:?}", q.op),
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn execute_query(
    program: &Program,
    q: &QueryDecl,
    owners: &HashMap<String, (ScopeId, OctalAnchor)>,
    boundaries: &HashMap<String, BoundaryAdmissibility>,
    carriers: &HashMap<String, OrderedCarrier>,
    frg_links: &HashMap<String, FrgLinkDecl>,
    walk_nodes: &HashMap<String, BlindNode>,
    walk_traces: &HashMap<String, CommitTrace>,
    walk_lineages: &HashMap<String, u32>,
    walk_closures: &HashMap<String, Option<ClosureWitness>>,
    walk_edge_steps: &HashMap<String, Vec<(Q4Axis, LocalContrast)>>,
    walk_fold_roundtrip_ok: &HashMap<String, bool>,
    causal: Option<(i64, i64, i64)>,
    permit_issue_ids: &HashMap<String, u64>,
    settlement_receipts: &[SettlementReceipt],
    ctl_decls: &[CtlDecl],
    inject_decls: &HashMap<String, InjectDecl>,
    rebalance_decls: &HashMap<String, RebalanceDecl>,
    curl_loops: &HashMap<String, ExecutedCurlLoop>,
    respools: &HashMap<String, ExecutedRespool>,
    hw_jits: &HashMap<String, HwJitDecl>,
    fused_cuts: &HashMap<String, FusedCutDecl>,
    live_hw_loops: &HashMap<String, LiveHwLoopDecl>,
    bare_metal_probes: &HashMap<String, BareMetalProbeDecl>,
    multicore_meshes: &HashMap<String, MulticoreMeshDecl>,
) -> Result<QueryResult, AoError> {
    Ok(match q.op.as_str() {
        "q4_expand" => {
            let bname = get_ident_field(q, "boundary").unwrap();
            let adm = boundaries.get(bname).unwrap();
            QueryResult::Q4Expand(audit_q4_exhaustive_legs_on_boundary(adm))
        }
        "carrier_order" => {
            let left = carriers.get(get_ident_field(q, "left").unwrap()).unwrap();
            let right = carriers.get(get_ident_field(q, "right").unwrap()).unwrap();
            let sa = carriers.get(get_ident_field(q, "split_a").unwrap()).unwrap();
            let sb = carriers.get(get_ident_field(q, "split_b").unwrap()).unwrap();
            QueryResult::CarrierOrder {
                fwd_ne_rev: left != right,
                counts_eq: left.ledger_counts() == right.ledger_counts()
                    && sa.ledger_counts() == sb.ledger_counts(),
                net_zero: left.ledger_counts().net_balance() == 0,
                split_ne: sa != sb && sa.split_at_first_hinge() != sb.split_at_first_hinge(),
            }
        }
        "graded_q4" => {
            let mut grades = [0u32; 5];
            let mut all_81_bijective = true;
            for code in 0..81u8 {
                let cell = GradedQ4Cell::from_code(code).unwrap();
                if cell.to_code() != code || GradedQ4Cell::decode_u8(cell.encode_u8()) != Some(cell)
                {
                    all_81_bijective = false;
                }
                grades[cell.grade() as usize] += 1;
            }
            let euler = (grades[0] as i32) - (grades[1] as i32) + (grades[2] as i32)
                - (grades[3] as i32)
                + (grades[4] as i32);
            let mut roundtrips_486_ok = true;
            let base_levels = [
                GradedQ4Cell::from_code(5).unwrap(),
                GradedQ4Cell::from_code(21).unwrap(),
                GradedQ4Cell::from_code(40).unwrap(),
                GradedQ4Cell::from_code(63).unwrap(),
                GradedQ4Cell::from_code(79).unwrap(),
                GradedQ4Cell::from_code(11).unwrap(),
            ];
            for pos in 0..6usize {
                for code in 0..81u8 {
                    let mut levels = base_levels;
                    levels[pos] = GradedQ4Cell::from_code(code).unwrap();
                    let route = GradedQ4Route::new(
                        levels,
                        OctaveRank::new(pos as u8).unwrap(),
                        IncomingEdge::Axis(Q4Axis::ALL[pos % 4]),
                        BoundaryRole::BetweenH1,
                    );
                    if GradedQ4Route::decode_payload_u48(
                        route.encode_payload_u48(),
                        route.rank,
                        route.incoming,
                        route.role,
                    ) != Some(route)
                        || GradedQ4Route::decode_payload_base81(
                            route.encode_payload_base81(),
                            route.rank,
                            route.incoming,
                            route.role,
                        ) != Some(route)
                    {
                        roundtrips_486_ok = false;
                    }
                }
            }
            QueryResult::GradedQ4 {
                grades,
                euler,
                all_81_bijective,
                roundtrips_486_ok,
                payload_bits: GradedQ4Route::PAYLOAD_BITS_DIRECT,
                min_entropy_bits: GradedQ4Route::PAYLOAD_BITS_MIN_ENTROPY,
            }
        }
        "fold_roundtrip" => {
            let wname = get_ident_field(q, "walk").unwrap();
            let node = walk_nodes.get(wname).unwrap();
            let ok = *walk_fold_roundtrip_ok.get(wname).unwrap();
            QueryResult::FoldRoundtrip {
                lossless: ok,
                inner_len: node.carrier.len(),
                dwell_m: node.last_dwell_m,
            }
        }
        "independent_projections" => {
            let steps = get_int_field(q, "markov_steps").unwrap_or(4) as usize;
            QueryResult::IndependentProjections(compare_independent_projections(program, steps))
        }
        "hinge_slide" => {
            let open_adm = boundaries.get(get_ident_field(q, "open").unwrap()).unwrap();
            let blk_adm = boundaries.get(get_ident_field(q, "blocked").unwrap()).unwrap();
            let w_open_name = get_ident_field(q, "walk_open").unwrap();
            let w_blk_name = get_ident_field(q, "walk_blocked").unwrap();
            let node_open = walk_nodes.get(w_open_name).unwrap();
            let node_blk = walk_nodes.get(w_blk_name).unwrap();
            let cl_open = walk_closures.get(w_open_name).and_then(|x| *x).unwrap();
            let cl_blk = walk_closures.get(w_blk_name).and_then(|x| *x).unwrap();

            // Also execute live post-hinge branching on BlindNode under both boundaries
            let count_live_branches = |adm: &BoundaryAdmissibility| -> usize {
                let (choices, n) = adm.admissible_post_hinge_choices();
                let mut committed = 0usize;
                for &ch in &choices[..n] {
                    let mut n0 = BlindNode::blank(ScopeId::new(9), OctalAnchor::new(9));
                    let mut t0 = CommitTrace::new();
                    n0.step_edge(adm, Q4Axis::E1, LocalContrast::Pos, &mut t0);
                    n0.step_hinge(adm, HingeZero, &mut t0);
                    if n0.step_post_hinge_choice(adm, ch, Q4Axis::E1, &mut t0)
                        == StepOutcome::Committed
                    {
                        committed += 1;
                    }
                }
                committed
            };

            QueryResult::HingeSlide {
                open_proj: evaluate_hinge_slide(open_adm).unwrap(),
                blocked_proj: evaluate_hinge_slide(blk_adm).unwrap(),
                live_open_dwells: node_open.last_dwell_m,
                live_blocked_dwells: node_blk.last_dwell_m,
                live_blocked_steps: node_blk.blocked_steps,
                live_open_branches: count_live_branches(open_adm),
                live_blocked_branches: count_live_branches(blk_adm),
                live_open_rd: cl_open.rd,
                live_blocked_rd: cl_blk.rd,
            }
        }
        "mirror_check" => {
            let bname = get_ident_field(q, "boundary").unwrap();
            let adm = boundaries.get(bname).unwrap();
            QueryResult::MirrorCheck(
                audit_mirror_invariance_on_boundary(adm, Q4Axis::E1, 0).unwrap(),
            )
        }
        "rcd_between" => {
            let ba = boundaries
                .get(get_ident_field(q, "boundary_a").unwrap())
                .unwrap();
            let bb = boundaries
                .get(get_ident_field(q, "boundary_b").unwrap())
                .unwrap();
            let da = get_int_field(q, "dwells_a").unwrap() as usize;
            let db = get_int_field(q, "dwells_b").unwrap() as usize;
            let pa = Rational::new(
                get_int_field(q, "phase_a_num").unwrap() as i128,
                get_int_field(q, "phase_a_den").unwrap() as i128,
            );
            let pb = Rational::new(
                get_int_field(q, "phase_b_num").unwrap() as i128,
                get_int_field(q, "phase_b_den").unwrap() as i128,
            );
            QueryResult::CoupledRcd(audit_coupled_rcd_between(ba, bb, da, db, pa, pb).unwrap())
        }
        "dn02_clip" => {
            let wname = get_ident_field(q, "walk").unwrap();
            let trace = walk_traces.get(wname).unwrap();
            let wa = get_int_field(q, "width_a").unwrap() as i128;
            let wb = get_int_field(q, "width_b").unwrap() as i128;
            let grant = get_int_field(q, "grant").unwrap() as i128;
            QueryResult::Dn02Clip {
                clip_a: evaluate_window_clip_from_trace(trace, wa, grant),
                clip_b: evaluate_window_clip_from_trace(trace, wb, grant),
            }
        }
        "stokes" => {
            let wname = get_ident_field(q, "walk").unwrap();
            let trace = walk_traces.get(wname).unwrap();
            let region_mask = get_int_field(q, "region_mask").unwrap_or(0b0011) as u16;
            let win = get_window_field(q, "window")
                .and_then(aod_observe::require_return_window)
                .unwrap_or_else(|| HalfOpenWindow::new(0, 12).unwrap());
            QueryResult::Stokes(audit_stokes_on_region(trace, region_mask, win))
        }
        "frg_audit" => {
            let (sa, _) = owners[get_ident_field(q, "owner_a").unwrap()];
            let (sb, _) = owners[get_ident_field(q, "owner_b").unwrap()];
            let steps_a = &walk_edge_steps[get_ident_field(q, "walk_a").unwrap()];
            let steps_b = &walk_edge_steps[get_ident_field(q, "walk_b").unwrap()];
            let adm_a = &boundaries[get_ident_field(q, "boundary_a").unwrap()];
            let adm_b = &boundaries[get_ident_field(q, "boundary_b").unwrap()];
            let iso_link = &frg_links[get_ident_field(q, "iso_link").unwrap()];
            let ring_link = &frg_links[get_ident_field(q, "ring_link").unwrap()];
            assert_eq!(iso_link.adm, 0, "iso_link must declare adm = 0");
            assert_eq!(ring_link.adm, 1, "ring_link must declare adm = 1");
            let (kc, kr, kp) = causal.unwrap();
            QueryResult::FrgAudit(audit_frg_multi_owner(
                sa,
                sb,
                steps_a,
                adm_a,
                steps_b,
                adm_b,
                ring_link.weight as i128,
                kc,
                kr,
                kp,
            ))
        }
        "cancel_zero" => {
            let c_cancel = &carriers[get_ident_field(q, "cancelled").unwrap()];
            let c_bound = &carriers[get_ident_field(q, "bound").unwrap()];
            QueryResult::ThreeWayZero(audit_three_way_zero_from_carriers(c_cancel, c_bound))
        }
        "delta_bip" => {
            let wname = get_ident_field(q, "walk").unwrap();
            let trace = &walk_traces[wname];
            let lid = walk_lineages[wname];
            let closures = extract_lineage_closures(trace, lid);
            let win = get_window_field(q, "window")
                .and_then(aod_observe::require_return_window)
                .unwrap();
            let split = get_int_field(q, "split").unwrap_or((win.start() + win.end()) / 2);
            let w_left = HalfOpenWindow::new(win.start(), split).unwrap();
            let w_right = HalfOpenWindow::new(split, win.end()).unwrap();
            let full_bips = delta_bip_window(&closures, lid, win);
            let left_bips = delta_bip_window(&closures, lid, w_left);
            let right_bips = delta_bip_window(&closures, lid, w_right);
            QueryResult::DeltaBip {
                total_closures: closures.len(),
                full_bips,
                left_bips,
                right_bips,
                additive_exact: left_bips + right_bips == full_bips,
            }
        }
        "markov_quotient" => {
            let steps = get_int_field(q, "steps").unwrap_or(4) as usize;
            QueryResult::MarkovQuotient(audit_emergent_markov_q4(steps))
        }
        "permit_audit" => {
            let pname = get_ident_field(q, "permit").unwrap();
            let wname = get_ident_field(q, "walk").unwrap();
            let width = get_int_field(q, "clip_width").unwrap() as i128;
            let grant = get_int_field(q, "grant").unwrap() as i128;
            let clip = evaluate_window_clip_from_trace(&walk_traces[wname], width, grant);
            let expected_issue = permit_issue_ids.get(pname).copied();
            let matched = settlement_receipts
                .iter()
                .find(|r| Some(r.issue_id) == expected_issue);
            QueryResult::PermitAudit {
                trace_derived_surplus: clip.payable_x_shed,
                settled_issue_id: matched.map(|r| r.issue_id),
                burden_reconciled: matched
                    .map(|r| r.charged_burden == clip.payable_x_shed)
                    .unwrap_or(false),
            }
        }
        "dps_zero_dwell_t3b" => {
            let (sa, anca) = owners[get_ident_field(q, "owner_a").unwrap()];
            let (sb, _) = owners[get_ident_field(q, "owner_b").unwrap()];
            let adm = boundaries[get_ident_field(q, "boundary").unwrap()];
            let burst = get_int_field(q, "dwell_burst").unwrap_or(10_000) as u32;

            let mut owner = SelfOwner::new(sa, anca);
            let mut arena = DpsArena::new(sa, anca);

            // Cross-owner direct arena write must fail closed
            let cross_owner_arena_denied = arena.burn_scratch_dwell(sb)
                == Err(DpsError::CrossOwnerArenaWriteDenied {
                    caller: sb,
                    target: sa,
                });

            // Open edge + hinge before burning 10,000+ consecutive 0_D dwells
            owner
                .step_edge(sa, &adm, Q4Axis::E1, LocalContrast::Pos)
                .unwrap();
            owner.step_hinge(sa, &adm, HingeZero).unwrap();
            let trace_len_before_burst = owner.trace().len();

            let mut last_tok = None;
            for _ in 0..burst {
                let _ = owner.step_dwell(sa, &adm, DwellZero).unwrap();
                last_tok = Some(arena.burn_scratch_dwell(sa).unwrap());
            }
            let trace_len_after_burst = owner.trace().len();
            let retained_count_after_burst = arena.retained_count();
            let zero_retained_trace_growth = trace_len_after_burst == trace_len_before_burst
                && retained_count_after_burst == 0;

            // Close the loop and fold carrier
            owner
                .step_edge(sa, &adm, Q4Axis::E1, LocalContrast::Neg)
                .unwrap();
            let carrier_after_burst = owner.node().carrier;
            let pkt = owner.fold_for_between(sa, sa).unwrap().unwrap();

            // 1-cycle top-down scratch reset invalidates prior ScratchToken (V05 = 305)
            let expired_tok = last_tok.unwrap();
            let scratch_reset_epoch = arena.reset_scratch_epoch(sa).unwrap();
            let v05_expired_rejected = arena.retain_hinge_cell(sa, &pkt.envelope, Some(expired_tok))
                == Err(DpsError::V05ExpiredScratchRef {
                    token_epoch: 1,
                    current_epoch: scratch_reset_epoch,
                });
            // Valid retain after reset succeeds
            let _ = arena.retain_hinge_cell(sa, &pkt.envelope, None).unwrap();

            // Retain the legacy schema field, checking exact RD for both parities.
            let mut parity_m_0_1_2_3 = [false; 4];
            for m in 0..4usize {
                let mut probe = BlindNode::blank(sa, anca);
                let mut tr = CommitTrace::new();
                probe.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut tr);
                probe.step_hinge(&adm, HingeZero, &mut tr);
                for _ in 0..m {
                    probe.step_dwell(&adm, DwellZero, &mut tr);
                }
                probe.step_edge(&adm, Q4Axis::E1, LocalContrast::Neg, &mut tr);
                parity_m_0_1_2_3[m] = certify_minimal_closure(&tr)
                    .is_some_and(|w| w.dwell_m == m && w.rd == 3 + m);
            }

            // Zero-omitting .t3b ternary-radix trie + 0-alloc R \ s bitmask overlay
            let mut trie = T3bTrie::new();
            let idx0 = trie
                .insert_carrier(pkt.envelope.cert_digest, &carrier_after_burst, burst)
                .unwrap();
            let second_carrier = OrderedCarrier::from_slice(&[
                afc_core::CarrierAtom::NEG,
                afc_core::CarrierAtom::HINGE,
                afc_core::CarrierAtom::POS,
            ])
            .unwrap();
            let _idx1 = trie.insert_carrier(0x2026_0505, &second_carrier, 0).unwrap();

            let mut overlay = T3bMaskOverlay::empty();
            let full_digest = trie.active_digest(&overlay);
            let full_count = trie.active_count(&overlay);
            overlay.mask_out(idx0);
            let masked_ok = trie.active_count(&overlay) == full_count - 1
                && trie.lookup_with_overlay(pkt.envelope.cert_digest, &overlay).is_none()
                && trie.lookup_with_overlay(0x2026_0505, &overlay).is_some()
                && trie.active_digest(&overlay) != full_digest;
            overlay.restore(idx0);
            let restored_ok = trie.active_count(&overlay) == full_count
                && trie.active_digest(&overlay) == full_digest
                && trie.lookup_with_overlay(pkt.envelope.cert_digest, &overlay).is_some();

            QueryResult::DpsZeroDwellT3b {
                dwell_burst: burst,
                trace_len_before_burst,
                trace_len_after_burst,
                zero_retained_trace_growth,
                retained_count_after_burst,
                scratch_reset_epoch,
                v05_expired_rejected,
                cross_owner_arena_denied,
                parity_m_0_1_2_3,
                t3b_stored_dwell_bytes: trie.stored_dwell_bytes(),
                t3b_omitted_dwell_symbols: trie.omitted_dwell_symbols(),
                t3b_non_dwell_bytes: trie.stored_non_dwell_bytes(),
                overlay_mask_and_restore_exact: masked_ok && restored_ok,
            }
        }
        "live_ctl_containment" => {
            let (sa, _) = owners[get_ident_field(q, "owner_a").unwrap()];
            let (sb, _) = owners[get_ident_field(q, "owner_b").unwrap()];
            let base_adm = boundaries[get_ident_field(q, "boundary").unwrap()];
            let cross_weight = get_int_field(q, "cross_weight").unwrap_or(3) as i128;
            let feed_cap = get_int_field(q, "feed_capacity").unwrap_or(2) as usize;

            // ONE continuously running multi-owner chamber wrapped in an interposed containment shell
            let chamber = LiveChamber::new(sa, sb, base_adm, base_adm, base_adm.adm_link, cross_weight);
            let mut shell = InterposedContainmentShell::wrap(chamber, feed_cap);

            let mut cycles = Vec::new();
            let mut clamped_feed_rejected = false;

            for ctl in ctl_decls {
                if ctl.path == "/ctl" && ctl.key == "adm" {
                    shell.chamber.ctl_toggle_link_adm(ctl.value as u8).unwrap();
                    cycles.push(shell.step_contained());
                } else if ctl.path == "/ctl/valve" && ctl.key == "open" {
                    let open = ctl.value != 0;
                    shell.set_outer_valve(open).unwrap();
                    if !open {
                        // Prove outer kill-switch rejects /between/feed ingress when clamped
                        let probe_pkt = shell
                            .chamber
                            .owner_a
                            .fold_for_between(sa, sb)
                            .unwrap()
                            .unwrap();
                        if shell.inject_via_feed(probe_pkt) == Err(NamespaceError::OuterValveClamped)
                        {
                            clamped_feed_rejected = true;
                        }
                        cycles.push(shell.step_contained());
                    }
                }
            }

            let cuts_strictly_monotonic = cycles
                .windows(2)
                .all(|w| w[1].owner_a_cut_after > w[0].owner_a_cut_after && w[1].owner_b_cut_after > w[0].owner_b_cut_after);
            let epochs_strictly_monotonic = cycles
                .windows(2)
                .all(|w| w[1].dps_epoch_a > w[0].dps_epoch_a && w[1].dps_epoch_b > w[0].dps_epoch_b);
            let observables: Vec<i128> = cycles.iter().map(|c| c.total_cycle_observable).collect();

            // Op_e = 1 measured strictly in-place from ONE chamber (cycle 1 adm=1 vs cycle 0 adm=0)
            let op_e_inplace = if cycles.len() >= 4
                && cycles[1].total_cycle_observable != cycles[0].total_cycle_observable
                && cycles[2].total_cycle_observable == cycles[0].total_cycle_observable
                && cycles[3].total_cycle_observable == cycles[1].total_cycle_observable
            {
                1
            } else {
                0
            };
            let zero_residue_on_clamp = cycles
                .iter()
                .filter(|c| c.link_adm == 0)
                .all(|c| c.cross_delta_in_traces == 0 && c.delivered_this_cycle == 0);
            let all_expose_lossless = cycles.iter().all(|c| c.expose_lossless);
            let inner_bypass_denied = matches!(
                shell.attempt_inner_direct_bypass("/host/direct_escape"),
                Err(NamespaceError::InterposedBypassDenied { .. })
            );

            QueryResult::LiveCtlContainment {
                outer_observe_entries: shell.outer_observe_log.len(),
                cycles,
                cuts_strictly_monotonic,
                epochs_strictly_monotonic,
                observables,
                op_e_inplace,
                zero_residue_on_clamp,
                clamped_feed_rejected,
                inner_bypass_denied,
                all_expose_lossless,
            }
        }
        "sheddic_audit" => {
            let rname = get_ident_field(q, "rebalance").unwrap();
            let rdecl = &rebalance_decls[rname];
            // Wire Stmt::Inject (/between/inject { capacity, burst }) directly into SpscBetweenRing!
            let (effective_ring_capacity, effective_burst) =
                if let Some(inj) = inject_decls.get("/between/inject") {
                    (inj.capacity, inj.burst)
                } else {
                    (rdecl.ring_capacity, rdecl.burst)
                };
            let cfg = RebalanceConfig {
                window_width: rdecl.window as i128,
                c_close: rdecl.c_close as i128,
                endo_cap: rdecl.endo_cap as i128,
                redir_cap: rdecl.redir_cap as i128,
                between_adm: rdecl.between_adm as u8,
                gain_g: rdecl.gain as i128,
                period_p: rdecl.period as i128,
                ring_capacity: effective_ring_capacity,
            };
            let incoming: Vec<i128> = rdecl.incoming.iter().map(|&v| v as i128).collect();
            let session = run_rebalance_session(cfg, &incoming, effective_burst);
            require_complete(q, "rebalance", session.stopped)?;
            let audit = checked_audit(q, try_audit_sheddic_session(&session))?;
            let cuts_j_next: Vec<ExactFrac> = session.cuts.iter().map(|c| c.j_k_plus_1).collect();
            QueryResult::SheddicAudit {
                report: audit,
                spsc_enqueued: session.spsc_enqueued,
                spsc_dequeued: session.spsc_dequeued,
                effective_ring_capacity,
                effective_burst,
                cuts_j_next,
                not_self_pre_digest: session.not_self_pre_digest,
                not_self_post_digest: session.not_self_post_digest,
            }
        }
        "monon_zoom" => {
            let left_name = get_ident_field(q, "left").unwrap();
            let right_name = get_ident_field(q, "right").unwrap();
            let respool_name = get_ident_field(q, "respool").unwrap();

            let left = &curl_loops[left_name];
            let right = &curl_loops[right_name];
            let rp = &respools[respool_name];

            // Real two-owner coupling of loop_p1 and loop_p2 across /between/impact (BetweenChannel)
            let sa = ScopeId::new(91);
            let sb = ScopeId::new(92);
            let mut owner_p1 = SelfOwner::new(sa, OctalAnchor::new(910));
            let mut owner_p2 = SelfOwner::new(sb, OctalAnchor::new(920));

            for _ in 0..left.decl.cycles {
                owner_p1
                    .step_edge(sa, &left.boundary, left.decl.axis, LocalContrast::Pos)
                    .unwrap();
                owner_p1.step_hinge(sa, &left.boundary, HingeZero).unwrap();
                for _ in 0..left.decl.dwell_m {
                    owner_p1.step_dwell(sa, &left.boundary, DwellZero).unwrap();
                }
                owner_p1
                    .step_edge(sa, &left.boundary, left.decl.axis, LocalContrast::Neg)
                    .unwrap();
            }
            for _ in 0..right.decl.cycles {
                owner_p2
                    .step_edge(sb, &right.boundary, right.decl.axis, LocalContrast::Pos)
                    .unwrap();
                owner_p2.step_hinge(sb, &right.boundary, HingeZero).unwrap();
                for _ in 0..right.decl.dwell_m {
                    owner_p2
                        .step_dwell(sb, &right.boundary, DwellZero)
                        .unwrap();
                }
                owner_p2
                    .step_edge(sb, &right.boundary, right.decl.axis, LocalContrast::Neg)
                    .unwrap();
            }

            let expected_inner_p1 = owner_p1.node().carrier;
            let expected_inner_p2 = owner_p2.node().carrier;

            let impact_adm = left.boundary.adm_link & right.boundary.adm_link;
            let mut impact_ch = BetweenChannel::new(sa, sb, impact_adm);

            let pkt_12 = owner_p1.fold_for_between(sa, sb).unwrap().unwrap();
            let pkt_21 = owner_p2.fold_for_between(sb, sa).unwrap().unwrap();
            let inner_env = pkt_12.envelope;

            let mut impact_expose_exact = true;
            let evt_1 = match impact_ch.send_a_to_b(&owner_p1, pkt_12) {
                Ok(()) => {
                    let recv = impact_ch.recv_at_b(&mut owner_p2).unwrap();
                    let unpacked = owner_p2
                        .expose_envelope(sb, &recv.envelope)
                        .unwrap()
                        .unwrap();
                    if unpacked != expected_inner_p1 {
                        impact_expose_exact = false;
                    }
                    Some(TurnstileEvent {
                        from_scope: recv.from_scope,
                        to_scope: recv.to_scope,
                        envelope: recv.envelope,
                        axis: Q4Axis::E1,
                    })
                }
                Err(BetweenError::BoundaryClosed) => None,
                Err(other) => panic!("unexpected /between/impact error p1->p2: {:?}", other),
            };
            let evt_2 = match impact_ch.send_b_to_a(&owner_p2, pkt_21) {
                Ok(()) => {
                    let recv = impact_ch.recv_at_a(&mut owner_p1).unwrap();
                    let unpacked = owner_p1
                        .expose_envelope(sa, &recv.envelope)
                        .unwrap()
                        .unwrap();
                    if unpacked != expected_inner_p2 {
                        impact_expose_exact = false;
                    }
                    Some(TurnstileEvent {
                        from_scope: recv.from_scope,
                        to_scope: recv.to_scope,
                        envelope: recv.envelope,
                        axis: Q4Axis::E1,
                    })
                }
                Err(BetweenError::BoundaryClosed) => None,
                Err(other) => panic!("unexpected /between/impact error p2->p1: {:?}", other),
            };
            let impact_deliveries = impact_ch.delivered_total();

            // Drive outer-octave beat strictly via native TurnstileEvent packet arrivals
            // (zero manual counter/if gating!). When impact_adm == 0, both events are None
            // so outer_owner stays open/empty and classify_motif returns OpenEdge.
            let s_outer = ScopeId::new(90);
            let mut outer_owner = SelfOwner::new(s_outer, OctalAnchor::new(900));
            let outer_adm = BoundaryAdmissibility::UNIFORM_OPEN;
            let _ = outer_owner.step_octave_turnstile(s_outer, &outer_adm, evt_1.as_ref());
            let _ = outer_owner.step_octave_turnstile(s_outer, &outer_adm, evt_2.as_ref());
            let zoom = audit_monon_zoom(
                &inner_env,
                &outer_owner.node().carrier,
                outer_owner.trace(),
                &expected_inner_p1,
            );

            // Also verify LiveChamber::fold_outer_monon_beat() on coupled boundary
            let mut ch = LiveChamber::new(sa, sb, left.boundary, right.boundary, impact_adm, 3);
            let _ = ch.run_live_cycle();
            let chamber_beat = ch.fold_outer_monon_beat();
            let chamber_beat_valid = chamber_beat.verify_integrity();

            QueryResult::MononZoom {
                zoom,
                chamber_beat_valid,
                impact_adm,
                impact_deliveries,
                impact_expose_exact,
                left_cycles: left.cycles,
                right_cycles: right.cycles,
                left_dwell_m: left.node.last_dwell_m,
                right_dwell_m: right.node.last_dwell_m,
                respool_len: rp.decoded_bytes.len(),
                respool_roundtrip_exact: rp.decoded_bytes == rp.original_bytes
                    && rp.carriers.len() == rp.original_bytes.len(),
                unpermitted_respool_rejected: rp.unpermitted_rejected,
                duplicate_respool_rejected: rp.duplicate_rejected,
            }
        }
        "moving_stokes" => {
            let wname = get_ident_field(q, "walk").unwrap();
            let b_open_name = get_ident_field(q, "boundary_open").unwrap();
            let b_closed_name = get_ident_field(q, "boundary_closed").unwrap();
            let trace = &walk_traces[wname];
            let open_adm = boundaries[b_open_name];
            let closed_adm = boundaries[b_closed_name];
            let region_t = get_int_field(q, "region_t").unwrap() as u16;
            let region_t1 = get_int_field(q, "region_t1").unwrap() as u16;
            let win = get_window_field(q, "window")
                .and_then(aod_observe::require_return_window)
                .unwrap();
            QueryResult::MovingStokes {
                stokes: audit_moving_boundary_stokes(trace, region_t, region_t1, win),
                open_adm_link: open_adm.adm_link,
                closed_adm_link: closed_adm.adm_link,
            }
        }
        "wx_jit_tri_projection" => {
            let fwd_name = get_ident_field(q, "fwd").unwrap();
            let rev_name = get_ident_field(q, "rev").unwrap();
            let adm_mask = get_int_field(q, "adm_mask").unwrap_or(7) as u64;
            let dn02_plus = get_int_field(q, "dn02_plus").unwrap_or(4) as u64;
            let dn02_minus = get_int_field(q, "dn02_minus").unwrap_or(5) as u64;

            let fwd = carriers[fwd_name];
            let rev = carriers[rev_name];
            let w_fwd = TritRegisterWord::encode_ordered_carrier(&fwd).unwrap();
            let w_rev = TritRegisterWord::encode_ordered_carrier(&rev).unwrap();
            let order_preserved = w_fwd.raw_word() != w_rev.raw_word()
                && w_fwd.decode_ordered_carrier() == fwd
                && w_rev.decode_ordered_carrier() == rev;

            let safe_fwd = fwd.ledger_counts();
            let andn_fwd = w_fwd.read_only_ledger_counts();
            let andn_popcnt_matches_safe = andn_fwd.plus == safe_fwd.plus
                && andn_fwd.minus == safe_fwd.minus
                && andn_fwd.hinge == safe_fwd.hinge
                && andn_fwd.net_balance() == safe_fwd.net_balance();

            let ledger_kernel = TritLedgerRxKernel::compile().expect("W^X ledger kernel compile");
            let rx_fwd_packed = ledger_kernel.call(w_fwd.raw_word());
            let rx_ledger_matches_safe =
                rx_fwd_packed == TritRegisterWord::pack_popcnt_triad(andn_fwd);

            // Compile all 3 real stateful W^X RX tiers (Tier 0 SWAR, Tier 1 POPCNT, Tier 2 BMI1/BMI2)
            let t0 = TierKernelBundle::compile_for_tier(JitTier::Tier0Portable)
                .expect("Tier 0 W^X compile");
            let t1 = TierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt)
                .expect("Tier 1 W^X compile");
            let t2 =
                TierKernelBundle::compile_for_tier(JitTier::Tier2Bmi).expect("Tier 2 W^X compile");
            let all_three_tiers_strict_wx =
                t0.all_strict_wx() && t1.all_strict_wx() && t2.all_strict_wx();

            let mut dn02_carrier = OrderedCarrier::empty();
            for _ in 0..dn02_plus {
                dn02_carrier.push(afc_core::CarrierAtom::POS);
            }
            for _ in 0..dn02_minus {
                dn02_carrier.push(afc_core::CarrierAtom::NEG);
            }
            let dn02_word = TritRegisterWord::encode_ordered_carrier(&dn02_carrier).unwrap();

            let mut safe_adm = BoundaryAdmissibility::UNIFORM_OPEN;
            safe_adm.adm_e4 = [(adm_mask & 1) as u8; 4];
            safe_adm.adm_hinge = ((adm_mask >> 1) & 1) as u8;
            safe_adm.adm_dwell = ((adm_mask >> 2) & 1) as u8;
            let reg_adm = adm_mask_from_boundary(&safe_adm);

            // Pack a BlindRegPair into the canonical 64-bit Tri-Projection digest
            let pack_reg_digest = |class_id: u64, rp: BlindRegPair| -> u64 {
                if class_id == 3 {
                    (rp.vertex_bits() as u64) | ((rp.dwell_m() as u64) << 40)
                } else {
                    (rp.vertex_bits() as u64)
                        | ((rp.carrier & 0xFFFF_FFFF) << 8)
                        | ((rp.carrier_len() as u64) << 48)
                }
            };

            let run_class_on_bundle = |class_id: u64, b: &TierKernelBundle| -> u64 {
                let s0 = BlindRegPair::ZERO;
                match class_id {
                    0 => {
                        let s1 = b.stateful_step.step(
                            s0,
                            encode_reg_step_op(REG_STEP_POS, Q4Axis::E1),
                            reg_adm,
                        );
                        let s2 = b.stateful_step.step(
                            s1,
                            encode_reg_step_op(REG_STEP_POS, Q4Axis::E1),
                            reg_adm,
                        );
                        pack_reg_digest(0, s2)
                    }
                    1 => {
                        let s1 = b.stateful_step.step(
                            s0,
                            encode_reg_step_op(REG_STEP_POS, Q4Axis::E1),
                            reg_adm,
                        );
                        let s2 = b.stateful_step.step(
                            s1,
                            encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1),
                            reg_adm,
                        );
                        pack_reg_digest(1, s2)
                    }
                    2 => {
                        let s1 = b.stateful_step.step(
                            s0,
                            encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1),
                            reg_adm,
                        );
                        pack_reg_digest(2, s1)
                    }
                    3 => {
                        let s1 = b.stateful_step.step(
                            s0,
                            encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1),
                            reg_adm,
                        );
                        let s2 = b.stateful_step.step(
                            s1,
                            encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1),
                            reg_adm,
                        );
                        pack_reg_digest(3, s2)
                    }
                    4 => b.dn02_clip.clip(dn02_word.raw_word(), 6),
                    _ => 0,
                }
            };

            let class_names = [
                "equal_pos_pos",
                "opposite_pos_neg",
                "hinge_0h",
                "dwell_0d",
                "live_dn02",
            ];
            let mut tri_class_digests = Vec::with_capacity(5);
            let mut all_five_match = true;

            for (cid, cname) in class_names.iter().enumerate() {
                let class_id = cid as u64;
                let d_alg =
                    eval_pure_algebraic_class_digest(class_id, adm_mask, dn02_plus, dn02_minus);

                // Projection 2: Safe afc-core BlindNode execution
                let mut node = BlindNode::blank(ScopeId::new(111), OctalAnchor::new(1110));
                let mut trace = CommitTrace::new();
                let d_safe: u64 = match class_id {
                    0 => {
                        let _ =
                            node.step_edge(&safe_adm, Q4Axis::E1, LocalContrast::Pos, &mut trace);
                        let _ =
                            node.step_edge(&safe_adm, Q4Axis::E1, LocalContrast::Pos, &mut trace);
                        let w = TritRegisterWord::encode_ordered_carrier(&node.carrier).unwrap();
                        (node.vertex.bits() as u64)
                            | ((w.raw_word() & 0xFFFF_FFFF) << 8)
                            | ((node.carrier.len() as u64) << 48)
                    }
                    1 => {
                        let _ =
                            node.step_edge(&safe_adm, Q4Axis::E1, LocalContrast::Pos, &mut trace);
                        let _ =
                            node.step_edge(&safe_adm, Q4Axis::E1, LocalContrast::Neg, &mut trace);
                        let w = TritRegisterWord::encode_ordered_carrier(&node.carrier).unwrap();
                        (node.vertex.bits() as u64)
                            | ((w.raw_word() & 0xFFFF_FFFF) << 8)
                            | ((node.carrier.len() as u64) << 48)
                    }
                    2 => {
                        let _ = node.step_hinge(&safe_adm, HingeZero, &mut trace);
                        let w = TritRegisterWord::encode_ordered_carrier(&node.carrier).unwrap();
                        (node.vertex.bits() as u64)
                            | ((w.raw_word() & 0xFFFF_FFFF) << 8)
                            | ((node.carrier.len() as u64) << 48)
                    }
                    3 => {
                        let _ = node.step_dwell(&safe_adm, DwellZero, &mut trace);
                        let _ = node.step_dwell(&safe_adm, DwellZero, &mut trace);
                        (node.vertex.bits() as u64)
                            | ((node.active_dwell_burst as u64) << 40)
                            | ((trace.len() as u64) << 48)
                    }
                    4 => {
                        for _ in 0..dn02_plus {
                            let _ = node.step_edge(
                                &safe_adm,
                                Q4Axis::E1,
                                LocalContrast::Pos,
                                &mut trace,
                            );
                        }
                        for _ in 0..dn02_minus {
                            let _ = node.step_edge(
                                &safe_adm,
                                Q4Axis::E2,
                                LocalContrast::Neg,
                                &mut trace,
                            );
                        }
                        let clip = evaluate_window_clip_from_trace(&trace, 6, 18);
                        (clip.n_plus as u64)
                            | ((clip.n_minus as u64) << 8)
                            | ((clip.pressure_p as u64) << 16)
                            | ((clip.overhang_q_d as u64) << 24)
                    }
                    _ => 0,
                };

                // Projection 3: ALL THREE Native W^X RX tiers (T0 SWAR, T1 POPCNT, T2 BMI1/BMI2)
                let d_t0 = run_class_on_bundle(class_id, &t0);
                let d_t1 = run_class_on_bundle(class_id, &t1);
                let d_t2 = run_class_on_bundle(class_id, &t2);
                if d_alg != d_safe || d_safe != d_t0 || d_t0 != d_t1 || d_t1 != d_t2 {
                    all_five_match = false;
                }
                tri_class_digests.push(((*cname).to_string(), d_alg, d_safe, d_t0, d_t1, d_t2));
            }

            // Falsifier F7(a): Exhaustive 512 unseen stateful Q4 inputs + 64 unseen DN02 words
            let mut stateful_sweep_tested = 0usize;
            let mut stateful_sweep_all_tiers_exact = true;
            for vertex in 0u8..16 {
                for &axis in &Q4Axis::ALL {
                    for &kind in &[REG_STEP_POS, REG_STEP_NEG, REG_STEP_HINGE, REG_STEP_DWELL] {
                        for &am in &[0b11_1111u64, 0u64] {
                            let seed_len = (vertex % 11) + 1;
                            let seed_dwell = vertex.wrapping_mul(3);
                            let seed_carrier = ((vertex as u64).wrapping_mul(0x0123_4567_89AB)
                                & 0x3FFF_FFFF_FFFF_FFFF)
                                & ((1u64 << (seed_len * 2)) - 1);
                            let state_in = BlindRegPair::from_parts(
                                vertex,
                                seed_len,
                                seed_dwell,
                                seed_carrier,
                            );
                            let op = encode_reg_step_op(kind, axis);
                            let safe = step_state_word_safe(state_in, op, am);
                            let r0 = t0.stateful_step.step(state_in, op, am);
                            let r1 = t1.stateful_step.step(state_in, op, am);
                            let r2 = t2.stateful_step.step(state_in, op, am);
                            if safe != r0 || r0 != r1 || r1 != r2 || (am == 0 && safe != state_in) {
                                stateful_sweep_all_tiers_exact = false;
                            }
                            stateful_sweep_tested += 1;
                        }
                    }
                }
            }

            let mut dn02_sweep_tested = 0usize;
            let mut dn02_sweep_all_tiers_exact = true;
            for i in 0u64..64 {
                let mut w = i.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                w ^= w >> 29;
                w &= 0x3FFF_FFFF_FFFF_FFFF;
                let width = (i % 9) + 2;
                let safe_dn = dn02_clip_word_safe(w, width);
                if t0.dn02_clip.clip(w, width) != safe_dn
                    || t1.dn02_clip.clip(w, width) != safe_dn
                    || t2.dn02_clip.clip(w, width) != safe_dn
                {
                    dn02_sweep_all_tiers_exact = false;
                }
                dn02_sweep_tested += 1;
            }

            QueryResult::WxJitTriProjection {
                fwd_word: w_fwd.raw_word(),
                rev_word: w_rev.raw_word(),
                order_preserved,
                andn_popcnt_matches_safe,
                rx_ledger_matches_safe,
                tri_projection_5_of_5: all_five_match,
                tri_class_digests,
                stateful_sweep_tested,
                stateful_sweep_all_tiers_exact,
                dn02_sweep_tested,
                dn02_sweep_all_tiers_exact,
                tier0_sha256: t0.dn02_clip.proof().sha256_hex.clone(),
                tier1_sha256: t1.dn02_clip.proof().sha256_hex.clone(),
                tier2_sha256: t2.dn02_clip.proof().sha256_hex.clone(),
                all_three_tiers_strict_wx,
            }
        }
        "self_learning_jit_tiers" => {
            let jname = get_ident_field(q, "jit").unwrap();
            let jdecl = &hw_jits[jname];
            let ctl_hw = HwCtlThresholds {
                promote_max_rho_d: jdecl.promote_max_rho_d,
                demote_min_rho_d: jdecl.demote_min_rho_d,
                min_confirm_beats: jdecl.min_confirm_beats,
            };
            let profiles = run_four_closed_loop_profiles(ctl_hw);
            let t0 = TierKernelBundle::compile_for_tier(JitTier::Tier0Portable)
                .expect("Tier 0 compile");
            let t1 =
                TierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt).expect("Tier 1 compile");
            let t2 = TierKernelBundle::compile_for_tier(JitTier::Tier2Bmi).expect("Tier 2 compile");

            let t1_in_t0_rejected = verify_tier_machine_code(
                JitTier::Tier0Portable,
                &emit_dn02_clip_kernel_bytes(JitTier::Tier1Popcnt),
            )
            .is_err();
            let t2_in_t1_rejected = verify_tier_machine_code(
                JitTier::Tier1Popcnt,
                &emit_dn02_clip_kernel_bytes(JitTier::Tier2Bmi),
            )
            .is_err();

            QueryResult::SelfLearningJitTiers {
                profiles,
                t0_popcnt_ops: t0.total_popcnt_ops(),
                t0_vex_ops: t0.total_vex_ops(),
                t1_popcnt_ops: t1.total_popcnt_ops(),
                t1_vex_ops: t1.total_vex_ops(),
                t2_popcnt_ops: t2.total_popcnt_ops(),
                t2_vex_ops: t2.total_vex_ops(),
                cross_tier_isa_downgrade_rejected: t1_in_t0_rejected && t2_in_t1_rejected,
                all_three_tiers_strict_wx: t0.all_strict_wx()
                    && t1.all_strict_wx()
                    && t2.all_strict_wx(),
            }
        }
        "t3b_radix_and_confinement" => {
            let keys_n = get_int_field(q, "keys").unwrap_or(96) as usize;
            let mask_idx = get_int_field(q, "mask_index").unwrap_or(42) as usize;
            let respool_name = get_ident_field(q, "respool").unwrap();
            let rp = &respools[respool_name];

            // W^X kernel + poisoned-opcode scanner verification
            let t2_bundle =
                TierKernelBundle::compile_for_tier(JitTier::Tier2Bmi).expect("W^X kernel compile");
            let wx_maps_proof = t2_bundle.stateful_step.proof().clone();
            let poison_syscall_rejected = verify_machine_code(&[0x0f, 0x05, 0xc3]).is_err();
            let poison_int80_rejected = verify_machine_code(&[0xcd, 0x80, 0xc3]).is_err();
            let poison_fp_rejected = verify_machine_code(&[0xf2, 0x0f, 0x58, 0xc0, 0xc3]).is_err();
            let poison_indirect_jmp_rejected = verify_machine_code(&[0xff, 0xe0, 0xc3]).is_err();

            // Forked NoNewPrivs + Seccomp-BPF positive & negative confinement controls
            let mut dn02_carrier = OrderedCarrier::empty();
            for _ in 0..4 {
                dn02_carrier.push(afc_core::CarrierAtom::POS);
            }
            for _ in 0..5 {
                dn02_carrier.push(afc_core::CarrierAtom::NEG);
            }
            let dn02_word = TritRegisterWord::encode_ordered_carrier(&dn02_carrier).unwrap();
            let expected_confined_rx_digest =
                TritRegisterWord::pack_popcnt_triad(dn02_word.read_only_ledger_counts());
            let ledger_bytes = emit_trit_ledger_popcnt_bytes();
            let confinement =
                run_confined_rx_verification(&ledger_bytes, dn02_word.raw_word())
                    .expect("confined RX verification must succeed");

            // True O(depth <= 32) ternary-radix .t3b trie across 96 distinct keys
            let mut trie = T3bTrie::new();
            let mut keys = Vec::with_capacity(keys_n);
            let mut inserted_indices = Vec::with_capacity(keys_n);
            for i in 0..keys_n {
                let mut k = (i as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                k ^= k >> 27;
                k = k.wrapping_mul(0x3C79_AC49_2BA7_B653);
                let mut c = OrderedCarrier::empty();
                c.push(if i % 2 == 0 {
                    afc_core::CarrierAtom::POS
                } else {
                    afc_core::CarrierAtom::NEG
                });
                c.push(afc_core::CarrierAtom::HINGE);
                c.push(afc_core::CarrierAtom::DWELL);
                c.push(if i % 3 == 0 {
                    afc_core::CarrierAtom::NEG
                } else {
                    afc_core::CarrierAtom::POS
                });
                let idx = trie
                    .insert_committed_cell(CommittedCell {
                        key_digest: k,
                        carrier: c,
                        dwell_m: 2,
                    })
                    .expect("96 keys fit inside 128-entry .t3b trie");
                keys.push(k);
                inserted_indices.push(idx);
            }

            let mut overlay = T3bMaskOverlay::empty();
            let mut max_hops = 0usize;
            let mut total_hops = 0usize;
            let mut all_lookups_exact = true;
            for &k in &keys {
                let (entry, hops) = trie.lookup_with_overlay_counted(k, &overlay);
                if entry.map(|e| e.key_digest) != Some(k) {
                    all_lookups_exact = false;
                }
                if hops > max_hops {
                    max_hops = hops;
                }
                total_hops += hops;
            }
            let avg_hops_x100 = (total_hops * 100) / keys.len().max(1);

            // Counterfactual 0-alloc R \ s overlay mask & restore
            let target_idx = inserted_indices[mask_idx % inserted_indices.len()];
            let target_key = keys[mask_idx % keys.len()];
            overlay.mask_out(target_idx);
            let masked_gone = trie.lookup_with_overlay(target_key, &overlay).is_none();
            overlay.restore(target_idx);
            let restored_exact = trie
                .lookup_with_overlay(target_key, &overlay)
                .map(|e| e.key_digest)
                == Some(target_key);

            // Isolated AdapterFrame round-trip verification
            let frames = unspool_bytes_to_adapter_frames(&rp.original_bytes);
            let mut local_spent = HashSet::new();
            let p_ok = RuntimePermit {
                issue_id: 9901,
                owner: ScopeId::new(121),
                authorized_bytes: rp.original_bytes.len(),
            };
            let decoded_frames =
                respool_adapter_frames_with_permit(&frames, Some(p_ok), &mut local_spent)
                    .unwrap_or_default();
            let adapter_frame_roundtrip_ok = decoded_frames == rp.original_bytes
                && rp.decoded_bytes == rp.original_bytes
                && rp.unpermitted_rejected
                && rp.duplicate_rejected;

            QueryResult::T3bRadixAndConfinement {
                wx_maps_proof,
                poison_syscall_rejected,
                poison_int80_rejected,
                poison_fp_rejected,
                poison_indirect_jmp_rejected,
                confinement,
                expected_confined_rx_digest,
                t3b_keys_inserted: trie.len(),
                t3b_all_lookups_exact: all_lookups_exact,
                t3b_max_hops: max_hops,
                t3b_avg_hops_x100: avg_hops_x100,
                t3b_stored_dwell_bytes: trie.stored_dwell_bytes(),
                t3b_overlay_mask_and_restore_ok: masked_gone && restored_exact,
                adapter_frame_roundtrip_ok,
            }
        }
        "continuous_rollover" => {
            let cycles = get_int_field(q, "cycles").unwrap_or(520) as usize;
            let clamp_start = get_int_field(q, "clamp_start").unwrap_or(200) as usize;
            let clamp_end = get_int_field(q, "clamp_end").unwrap_or(300) as usize;
            QueryResult::ContinuousRollover(run_continuous_rollover_session(
                cycles,
                clamp_start,
                clamp_end,
            ))
        }
        "octave_turnstile_collision" => {
            let left_name = get_ident_field(q, "left").unwrap();
            let right_name = get_ident_field(q, "right").unwrap();
            let left = &curl_loops[left_name];
            let right = &curl_loops[right_name];

            let run_with_adm = |impact_adm: u8| -> (MononZoomReport, u32, bool) {
                let sa = ScopeId::new(141);
                let sb = ScopeId::new(142);
                let s_outer = ScopeId::new(140);
                let mut o1 = SelfOwner::new(sa, OctalAnchor::new(1410));
                let mut o2 = SelfOwner::new(sb, OctalAnchor::new(1420));
                let mut outer = SelfOwner::new(s_outer, OctalAnchor::new(1400));

                for _ in 0..left.decl.cycles {
                    o1.step_edge(sa, &left.boundary, left.decl.axis, LocalContrast::Pos)
                        .unwrap();
                    o1.step_hinge(sa, &left.boundary, HingeZero).unwrap();
                    for _ in 0..left.decl.dwell_m {
                        o1.step_dwell(sa, &left.boundary, DwellZero).unwrap();
                    }
                    o1.step_edge(sa, &left.boundary, left.decl.axis, LocalContrast::Neg)
                        .unwrap();
                }
                for _ in 0..right.decl.cycles {
                    o2.step_edge(sb, &right.boundary, right.decl.axis, LocalContrast::Pos)
                        .unwrap();
                    o2.step_hinge(sb, &right.boundary, HingeZero).unwrap();
                    for _ in 0..right.decl.dwell_m {
                        o2.step_dwell(sb, &right.boundary, DwellZero).unwrap();
                    }
                    o2.step_edge(sb, &right.boundary, right.decl.axis, LocalContrast::Neg)
                        .unwrap();
                }

                let inner_p1 = o1.node().carrier;
                let inner_p2 = o2.node().carrier;
                let mut ch = BetweenChannel::new(sa, sb, impact_adm & 1);
                let p12 = o1.fold_for_between(sa, sb).unwrap().unwrap();
                let p21 = o2.fold_for_between(sb, sa).unwrap().unwrap();
                let env_ref = p12.envelope;

                let mut expose_ok = true;
                let e1 = match ch.send_a_to_b(&o1, p12) {
                    Ok(()) => {
                        let r = ch.recv_at_b(&mut o2).unwrap();
                        if o2.expose_envelope(sb, &r.envelope).unwrap() != Some(inner_p1) {
                            expose_ok = false;
                        }
                        Some(TurnstileEvent {
                            from_scope: r.from_scope,
                            to_scope: r.to_scope,
                            envelope: r.envelope,
                            axis: Q4Axis::E1,
                        })
                    }
                    Err(BetweenError::BoundaryClosed) => None,
                    Err(other) => panic!("unexpected turnstile error: {:?}", other),
                };
                let e2 = match ch.send_b_to_a(&o2, p21) {
                    Ok(()) => {
                        let r = ch.recv_at_a(&mut o1).unwrap();
                        if o1.expose_envelope(sa, &r.envelope).unwrap() != Some(inner_p2) {
                            expose_ok = false;
                        }
                        Some(TurnstileEvent {
                            from_scope: r.from_scope,
                            to_scope: r.to_scope,
                            envelope: r.envelope,
                            axis: Q4Axis::E1,
                        })
                    }
                    Err(BetweenError::BoundaryClosed) => None,
                    Err(other) => panic!("unexpected turnstile error: {:?}", other),
                };

                let outer_adm = BoundaryAdmissibility::UNIFORM_OPEN;
                let _ = outer.step_octave_turnstile(s_outer, &outer_adm, e1.as_ref());
                let _ = outer.step_octave_turnstile(s_outer, &outer_adm, e2.as_ref());
                let z = audit_monon_zoom(&env_ref, &outer.node().carrier, outer.trace(), &inner_p1);
                (z, ch.delivered_total(), expose_ok)
            };

            let (zoom_open, impact_deliveries_open, impact_expose_exact) = run_with_adm(1);
            let (zoom_closed, impact_deliveries_closed, _) = run_with_adm(0);
            QueryResult::OctaveTurnstileCollision {
                zoom_open,
                zoom_closed,
                impact_deliveries_open,
                impact_deliveries_closed,
                impact_expose_exact,
            }
        }
        "streaming_sheddic" => {
            let rname = get_ident_field(q, "rebalance").unwrap();
            let impact_adm = get_int_field(q, "impact_adm").unwrap_or(1) as u8;
            let rdecl = &rebalance_decls[rname];
            let (effective_ring_capacity, effective_burst) =
                if let Some(inj) = inject_decls.get("/between/inject") {
                    (inj.capacity, inj.burst)
                } else {
                    (rdecl.ring_capacity, rdecl.burst)
                };
            let cfg = RebalanceConfig {
                window_width: rdecl.window as i128,
                c_close: rdecl.c_close as i128,
                endo_cap: rdecl.endo_cap as i128,
                redir_cap: rdecl.redir_cap as i128,
                between_adm: rdecl.between_adm as u8,
                gain_g: rdecl.gain as i128,
                period_p: rdecl.period as i128,
                ring_capacity: effective_ring_capacity,
            };
            let incoming: Vec<i128> = rdecl.incoming.iter().map(|&v| v as i128).collect();
            let run = |branch: &str, adm, observe, swap| {
                let workload = run_streaming_collision_workload(
                    cfg, &incoming, effective_burst, adm, observe, swap,
                );
                require_complete(q, branch, workload.rebalance.stopped)?;
                Ok::<_, AoError>(workload)
            };
            let on = run("on", impact_adm, true, false)?;
            let off = run("off", impact_adm, false, false)?;
            let swap = run("swap", impact_adm, true, true)?;
            let closed = run("closed", 0, true, false)?;
            let audit = checked_audit(
                q,
                try_audit_streaming_sheddic_workload(&on, &off, &swap, &closed),
            )?;
            QueryResult::StreamingSheddic(audit)
        }
        "fused_cut_wx_tiers" => {
            let cname = get_ident_field(q, "cut").unwrap();
            let _fdecl = &fused_cuts[cname];
            let sweep_n = get_int_field(q, "sweep_programs").unwrap_or(256) as usize;
            let dn02_cuts_n = get_int_field(q, "dn02_cuts").unwrap_or(64) as usize;
            let chamber_cycles = get_int_field(q, "chamber_cycles").unwrap_or(32) as usize;

            let f0 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier0Portable)
                .expect("Fused Tier 0 compile");
            let f1 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt)
                .expect("Fused Tier 1 compile");
            let f2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)
                .expect("Fused Tier 2 compile");

            let mut safe_res = Vec::with_capacity(sweep_n);
            let mut t0_res = Vec::with_capacity(sweep_n);
            let mut t1_res = Vec::with_capacity(sweep_n);
            let mut t2_res = Vec::with_capacity(sweep_n);
            for p in 0..sweep_n {
                let len = (p % 31) + 1;
                let mut ops = Vec::with_capacity(len);
                let mut seed = (p as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                for _ in 0..len {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let kind = ((seed >> 32) & 3) as u64;
                    let axis = Q4Axis::ALL[((seed >> 36) & 3) as usize];
                    ops.push(encode_reg_step_op(kind, axis) as u8);
                }
                let adm_mask = match p % 4 {
                    0 => 0b11_1111u64,
                    1 => 0b01_1111u64,
                    2 => 0b10_1011u64,
                    _ => 0u64,
                };
                let init = BlindRegPair::from_parts((p & 15) as u8, 0, (p & 7) as u8, 0);
                safe_res.push(step_fused_cut_safe(init, &ops, adm_mask).unwrap());
                t0_res.push(f0.fused_cut.run_cut(init, &ops, adm_mask).unwrap());
                t1_res.push(f1.fused_cut.run_cut(init, &ops, adm_mask).unwrap());
                t2_res.push(f2.fused_cut.run_cut(init, &ops, adm_mask).unwrap());
            }

            // Continuous LiveChamber rollover fused-cut batch equivalence
            let chamber_ops = [
                encode_reg_step_op(REG_STEP_POS, Q4Axis::E1) as u8,
                encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1) as u8,
                encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E2) as u8,
                encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E2) as u8,
                encode_reg_step_op(REG_STEP_NEG, Q4Axis::E3) as u8,
                encode_reg_step_op(REG_STEP_POS, Q4Axis::E4) as u8,
            ];
            let chamber_rep =
                run_fused_cut_chamber_batch(chamber_cycles, &chamber_ops, 0b11_1111).unwrap();
            let mut t2_chamber_state = BlindRegPair::ZERO;
            for _ in 0..chamber_cycles {
                let cyc_in = BlindRegPair::from_parts(t2_chamber_state.vertex_bits(), 0, 0, 0);
                t2_chamber_state = f2
                    .fused_cut
                    .run_cut(cyc_in, &chamber_ops, 0b11_1111)
                    .unwrap();
            }
            let equivalence = audit_fused_cut_equivalence(
                &safe_res,
                &t0_res,
                &t1_res,
                &t2_res,
                &chamber_rep,
                t2_chamber_state,
            );

            // 64 fused cut + inline DN02 clip programs
            let mut dn02_cuts_all_tiers_exact = true;
            for p in 0..dn02_cuts_n {
                let len = (p % 28) + 4;
                let mut ops = Vec::with_capacity(len);
                let mut rng = (p as u64 + 77).wrapping_mul(0x517C_C1B7_2722_0A95);
                for _ in 0..len {
                    rng = rng
                        .wrapping_mul(2862933555777941757)
                        .wrapping_add(3037000493);
                    let kind = ((rng >> 40) & 3) as u64;
                    let axis = Q4Axis::ALL[((rng >> 44) & 3) as usize];
                    ops.push(encode_reg_step_op(kind, axis) as u8);
                }
                let width = ((p % 7) + 2) as u64;
                let adm_mask = if p % 5 == 0 { 0b10_1111 } else { 0b11_1111 };
                let (_, safe_clip) =
                    step_fused_cut_and_dn02_safe(BlindRegPair::ZERO, &ops, adm_mask, width)
                        .unwrap();
                if f0
                    .fused_cut_dn02
                    .run_cut_dn02(BlindRegPair::ZERO, &ops, adm_mask, width)
                    != Some(safe_clip)
                    || f1
                        .fused_cut_dn02
                        .run_cut_dn02(BlindRegPair::ZERO, &ops, adm_mask, width)
                        != Some(safe_clip)
                    || f2
                        .fused_cut_dn02
                        .run_cut_dn02(BlindRegPair::ZERO, &ops, adm_mask, width)
                        != Some(safe_clip)
                {
                    dn02_cuts_all_tiers_exact = false;
                }
            }

            // 64-word fused DN02 batch equivalence
            let mut words64 = [0u64; 64];
            for (i, slot) in words64.iter_mut().enumerate() {
                let mut w = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                w ^= w >> 29;
                *slot = w & 0x3FFF_FFFF_FFFF_FFFF;
            }
            let safe_batch = fused_dn02_batch_safe(&words64, 6).unwrap();
            let dn02_batch64_all_tiers_exact = f0.fused_dn02_batch.run_batch(&words64, 6)
                == Some(safe_batch)
                && f1.fused_dn02_batch.run_batch(&words64, 6) == Some(safe_batch)
                && f2.fused_dn02_batch.run_batch(&words64, 6) == Some(safe_batch);

            // OOB ops_len (> 64) fail-closed check
            let oob = [0u8; 65];
            let oob_ops_len_rejected =
                step_fused_cut_safe(BlindRegPair::ZERO, &oob, 0b11_1111).is_none()
                    && f2.fused_cut.run_cut(BlindRegPair::ZERO, &oob, 0b11_1111).is_none();

            // Poisoned OOB & mid-instruction jump rejections + cross-tier downgrade rejections
            let poison_oob = [0x0F, 0x85, 0x00, 0xFF, 0xFF, 0xFF, 0xC3];
            let poison_oob_jump_rejected = matches!(
                verify_fused_tier_machine_code(JitTier::Tier2Bmi, &poison_oob),
                Err(JitError::JumpOutOfBounds { .. })
            );
            let poison_mid = [0x48, 0x89, 0xF8, 0x0F, 0x85, 0xF8, 0xFF, 0xFF, 0xFF, 0xC3];
            let poison_mid_insn_jump_rejected = matches!(
                verify_fused_tier_machine_code(JitTier::Tier2Bmi, &poison_mid),
                Err(JitError::JumpMidInstruction { .. })
            );
            let cross_tier_fused_downgrade_rejected = verify_fused_tier_machine_code(
                JitTier::Tier0Portable,
                &emit_fused_cut_dn02_kernel_bytes(JitTier::Tier1Popcnt),
            )
            .is_err()
                && verify_fused_tier_machine_code(
                    JitTier::Tier1Popcnt,
                    &emit_fused_cut_dn02_kernel_bytes(JitTier::Tier2Bmi),
                )
                .is_err();

            QueryResult::FusedCutWxTiers {
                equivalence,
                dn02_cuts_tested: dn02_cuts_n,
                dn02_cuts_all_tiers_exact,
                dn02_batch64_all_tiers_exact,
                oob_ops_len_rejected,
                t0_popcnt_ops: f0.total_popcnt_ops(),
                t0_vex_ops: f0.total_vex_ops(),
                t1_popcnt_ops: f1.total_popcnt_ops(),
                t1_vex_ops: f1.total_vex_ops(),
                t2_popcnt_ops: f2.total_popcnt_ops(),
                t2_vex_ops: f2.total_vex_ops(),
                backward_jumps_verified: f2.total_backward_jumps(),
                poison_oob_jump_rejected,
                poison_mid_insn_jump_rejected,
                cross_tier_fused_downgrade_rejected,
                all_three_tiers_strict_wx: f0.all_strict_wx()
                    && f1.all_strict_wx()
                    && f2.all_strict_wx(),
                t0_fused_sha256: f0.fused_cut.proof().sha256_hex.clone(),
                t1_fused_sha256: f1.fused_cut.proof().sha256_hex.clone(),
                t2_fused_sha256: f2.fused_cut.proof().sha256_hex.clone(),
            }
        }
        "live_hw_tick_click_loop" => {
            let lname = get_ident_field(q, "loop_cfg").unwrap();
            let ldecl = &live_hw_loops[lname];
            let ctl_live = HwCtlThresholds {
                promote_max_rho_d: ldecl.promote_max_rho_d,
                demote_min_rho_d: ldecl.demote_min_rho_d,
                min_confirm_beats: ldecl.min_confirm_beats,
            };
            let deterministic_profiles = run_four_closed_loop_profiles(HwCtlThresholds::DEFAULT);
            let live_loop = run_live_hw_tier0_closed_loop(ctl_live)
                .expect("live RDTSCP /hw/tier0 closed loop must succeed");
            QueryResult::LiveHwTickClickLoop {
                deterministic_profiles,
                live_loop,
            }
        }
        "baremetal_landlock_rapl_probe" => {
            let pname = get_ident_field(q, "probe").unwrap();
            let _pdecl = &bare_metal_probes[pname];

            let mut dn02_carrier = OrderedCarrier::empty();
            for _ in 0..4 {
                dn02_carrier.push(afc_core::CarrierAtom::POS);
            }
            for _ in 0..5 {
                dn02_carrier.push(afc_core::CarrierAtom::NEG);
            }
            let dn02_word = TritRegisterWord::encode_ordered_carrier(&dn02_carrier).unwrap();
            let expected_confined_digest =
                TritRegisterWord::pack_popcnt_triad(dn02_word.read_only_ledger_counts());
            let ledger_bytes = emit_trit_ledger_popcnt_bytes();
            let seccomp_confinement =
                run_confined_rx_verification(&ledger_bytes, dn02_word.raw_word())
                    .expect("confined RX verification must succeed");
            let landlock =
                run_landlock_ruleset_verification().expect("Landlock probe must not error");

            let f2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)
                .expect("Fused Tier 2 compile");
            let mut words64 = [0u64; 64];
            for (i, slot) in words64.iter_mut().enumerate() {
                *slot = ((i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)) & 0x3FFF_FFFF_FFFF_FFFF;
            }
            let rapl_delta = sample_rapl_delta_passive(|| {
                f2.fused_dn02_batch.run_batch(&words64, 6).unwrap_or(0)
            });

            QueryResult::BareMetalLandlockRaplProbe {
                seccomp_confinement,
                expected_confined_digest,
                landlock,
                rapl_delta,
            }
        }
        "multicore_spsc_causal" => {
            let mname = get_ident_field(q, "mesh").unwrap();
            let mdecl = &multicore_meshes[mname];
            let cpus_vec = allowed_cpus_list();
            let cpu0 = cpus_vec.first().copied().unwrap_or(0);
            let cpu1 = cpus_vec.get(1).copied().unwrap_or(cpu0);
            let online = online_cpu_count();

            fn pin_cpu(cpu: usize) -> bool {
                let p = pin_current_thread_to_cpu(cpu);
                p.pinned && p.verified_affinity
            }

            let deterministic = run_deterministic_cut_epoch_mesh(
                mdecl.cuts,
                mdecl.packets_per_open_cut,
                pin_cpu,
                [cpu0, cpu1],
            );
            let live_physical = run_live_physical_asymmetric_mesh(256, pin_cpu, [cpu0, cpu1]);
            QueryResult::MulticoreSpscCausal {
                deterministic,
                live_physical,
                online_cpus: online,
                flat_packet_bytes: core::mem::size_of::<FlatMeshPacket>(),
                flat_packet_align: core::mem::align_of::<FlatMeshPacket>(),
            }
        }
        "per_core_jit_scaling" => {
            let mname = get_ident_field(q, "mesh").unwrap();
            let _mdecl = &multicore_meshes[mname];
            let ctl_hw = HwCtlThresholds {
                promote_max_rho_d: get_int_field(q, "promote_max_rho_d").unwrap_or(4),
                demote_min_rho_d: get_int_field(q, "demote_min_rho_d").unwrap_or(12),
                min_confirm_beats: get_int_field(q, "min_confirm_beats").unwrap_or(2).max(1) as u32,
            };
            let heterogeneous = run_heterogeneous_per_core_jit(ctl_hw)
                .expect("heterogeneous per-core self-learning JIT must succeed");
            QueryResult::PerCoreJitScaling { heterogeneous }
        }
        other => panic!("unsupported query operation '{}'", other),
    })
}

pub fn get_ident_field<'a>(q: &'a QueryDecl, key: &str) -> Option<&'a str> {
    q.fields.iter().find_map(|f| {
        if f.key == key {
            if let FieldValue::Ident(ref s) = f.value {
                return Some(s.as_str());
            }
        }
        None
    })
}

pub fn get_int_field(q: &QueryDecl, key: &str) -> Option<i64> {
    q.fields.iter().find_map(|f| {
        if f.key == key {
            if let FieldValue::Int(v) = f.value {
                return Some(v);
            }
        }
        None
    })
}

pub fn get_window_field(q: &QueryDecl, key: &str) -> Option<WindowKind> {
    q.fields.iter().find_map(|f| {
        if f.key == key {
            if let FieldValue::Window(w) = f.value {
                return Some(w);
            }
        }
        None
    })
}

#[cfg(test)]
mod capacity_tests {
    use super::*;
    use afc_core::{MAX_CARRIER_LEN, MAX_TRACE_EVENTS};

    fn execute_body(body: &str) -> Result<Vec<ExecutedScope>, AoError> {
        execute_source(&format!(
            "scope S: a1 ⊢ (role = BETWEEN; boundary B: {{ adm(e1; B) = 1; }}; {body})"
        ))
    }

    fn assert_capacity(body: &str) {
        let err = execute_body(body).err().expect("truncated input succeeded");
        assert_eq!(err.stage, "execute", "{err}");
        assert_eq!(err.code, ErrorCode::CapacityExhausted, "{err}");
    }

    #[test]
    fn walk_stops_on_first_exhausted_slot_before_classification() {
        let steps = vec!["0_H"; MAX_CARRIER_LEN].join(" ~> ");
        let walk = format!("walk w on B: {steps}");
        let ok = execute_body(&format!("{walk};")).unwrap();
        assert_eq!(ok[0].walk_traces["w"].len(), MAX_CARRIER_LEN);
        for op in ["+eps@e1", "0_H", "0_D"] {
            assert_capacity(&format!("{walk} ~> {op} ~> Fold↑;"));
        }
    }

    #[test]
    fn walk_rejects_cut_trace_and_exposure_overflow() {
        let steps = vec!["Fold↑"; MAX_TRACE_EVENTS].join(" ~> ");
        let walk = format!("walk w on B: {steps}");
        let ok = execute_body(&format!("{walk};")).unwrap();
        assert_eq!(ok[0].walk_traces["w"].len(), MAX_TRACE_EVENTS);
        for op in ["Fold↑", "Expose↓", "0_H", "+eps@e1"] {
            assert_capacity(&format!("{walk} ~> {op};"));
        }
        for op in ["0_H", "0_D", "+eps@e1", "Fold↑"] {
            assert_capacity(&format!("walk w on B from {}: {op};", i64::MAX));
        }
    }

    #[test]
    fn curl_and_literal_carrier_fail_instead_of_truncating_or_panicking() {
        let cycles = MAX_CARRIER_LEN / 3 + 1;
        assert_capacity(&format!(
            "curl c on B {{ axis = e1; cycles = {cycles}; dwell_m = 0; }};"
        ));
        assert_capacity("curl c on B { axis = e1; cycles = 1; dwell_m = 4294967296; };");
        let atoms = vec!["0_H"; MAX_CARRIER_LEN + 1].join(" | ");
        assert_capacity(&format!("carrier c = [ {atoms} ];"));
    }

    #[test]
    fn blocked_and_collapsed_steps_do_not_charge_new_slots() {
        let n = MAX_CARRIER_LEN + 1;
        let blocked = vec!["+eps@e1"; n].join(" ~> ");
        let dwells = vec!["0_D"; n].join(" ~> ");
        let result = execute_body(&format!(
            "boundary C: {{ adm(e1; C) = 0; }}; walk w on C: {blocked} ~> {dwells};"
        ))
        .unwrap();
        let node = &result[0].walk_nodes["w"];
        assert_eq!(node.carrier.len(), 1);
        assert_eq!(node.active_dwell_burst, n as u32);
        assert_eq!(node.blocked_steps, n as u32);
    }

    #[test]
    fn sheddic_queries_reject_stopped_sessions_and_preserve_first_failing_cut() {
        for op in ["sheddic_audit", "streaming_sheddic"] {
            let body = |period| {
                format!(
                "rebalance R {{ period = {period}; incoming = [8, 6, 7, 5]; }};                  ? {op} {{ rebalance = R; }};"
            )
            };
            assert!(execute_body(&body(3)).is_ok());
            for (period, expected) in [
                (0, "cut 1: InvalidBoundary"),
                (i64::MAX, "cut 3: Arithmetic(Overflow)"),
            ] {
                let err = execute_body(&body(period))
                    .err()
                    .expect("partial session accepted");
                assert_eq!(err.code, ErrorCode::SheddicFailure, "{err}");
                assert!(err.message.contains(op), "{err}");
                assert!(err.message.contains(expected), "{err}");
            }
        }
    }

    #[test]
    fn completed_cuts_can_still_fail_the_query_audit() {
        // Source integers are i64. Use runtime records to exercise the i128 total.
        let width = i128::MAX / 3;
        let cfg = RebalanceConfig {
            window_width: width,
            c_close: 0,
            endo_cap: i128::MAX,
            redir_cap: 0,
            between_adm: 0,
            gain_g: 0,
            period_p: 1,
            ring_capacity: 1,
        };
        let w = run_streaming_collision_workload(cfg, &[width, width], 0, 1, true, false);
        assert_eq!(w.rebalance.stopped, None);
        let mut q = QueryDecl {
            kind: ao_tiny::QueryKind::Query,
            op: "sheddic_audit".into(),
            fields: Vec::new(),
            span: Span::new(1, 1),
        };
        let single = checked_audit(&q, try_audit_sheddic_session(&w.rebalance)).unwrap_err();
        q.op = "streaming_sheddic".into();
        let stream =
            checked_audit(&q, try_audit_streaming_sheddic_workload(&w, &w, &w, &w)).unwrap_err();
        for error in [single, stream] {
            assert_eq!(error.code, ErrorCode::SheddicFailure);
            assert!(error.message.contains("audit failed: Overflow"));
        }
    }
}
