//! Continuous cut `k -> k+1` boundary-hit rebalancing engine (`ao-runtime`).
//!
//! Strictly exact integer / rational arithmetic (zero floats):
//! - Window horizon clipping (`rho_omega^D = min(rho^D_eff, |omega|)`) with pending
//!   overhang `Q^D` carried forward into cut `k+1` (never dropped or truncated).
//! - Retained rebalancing `r_e = Phi_e^recurrent - Phi_e^independent` shifting next-cut
//!   flow strictly at `k+1`: `J_{k+1} = J_k + (A_k + q_k + g * sum r_e) / p`.
//! - Deterministic `SheddicPath` partitioning (`X_endo`, `X_exo`, `X_redir`, `X_open`)
//!   with exact conservation `X_endo + X_exo + X_redir + X_open == X_shedding`.
//! - `Fold↑ (Lift -> Close)` lifting positive `X_exo` up one octave into a verified
//!   `FoldedEnvelope`, plus bounded SPSC `/between/inject` backpressure and zero NOT-SELF leak.

use afc_core::{
    BetweenChannel, BetweenError, BetweenPacket, BlindNode, BoundaryAdmissibility, CommitTrace,
    FoldedEnvelope, HingeZero, LocalContrast, OctalAnchor, OrderedCarrier, Q4Axis, ScopeId,
    SelfOwner, StepOutcome, TurnstileEvent, MAX_CARRIER_LEN, MAX_TRACE_EVENTS,
};

use crate::namespace::{NamespaceError, SpscBetweenRing};

#[path = "exact.rs"]
mod exact;
pub use exact::{step_flow_rebalance, try_step_flow_rebalance, ArithmeticError, ExactFrac};

/// Structural state fingerprint of an unmounted `NOT-SELF` `SelfOwner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotSelfSnapshot {
    pub trace_digest: u64,
    pub trace_len: usize,
    pub cut: i64,
    pub carrier_len: usize,
    pub received_packets: u32,
}

impl NotSelfSnapshot {
    pub fn capture(owner: &SelfOwner) -> Self {
        Self {
            trace_digest: owner.trace_digest(),
            trace_len: owner.trace().len(),
            cut: owner.node().cut,
            carrier_len: owner.node().carrier.len(),
            received_packets: owner.received_packets(),
        }
    }
}

/// Count real structural mutations on an unmounted `NOT-SELF` `SelfOwner` between
/// pre-burst and post-burst snapshots (zero hardcoded `0`).
pub fn measure_not_self_leaks(owner: &SelfOwner, before: NotSelfSnapshot) -> usize {
    let after = NotSelfSnapshot::capture(owner);
    let mut leaks = 0usize;
    if after.trace_digest != before.trace_digest {
        leaks += 1;
    }
    if after.trace_len != before.trace_len {
        leaks += 1;
    }
    if after.cut != before.cut {
        leaks += 1;
    }
    if after.carrier_len != before.carrier_len {
        leaks += 1;
    }
    if after.received_packets != before.received_packets {
        leaks += 1;
    }
    leaks
}

/// Exact deterministic partitioning of positive shedding surplus `X_shedding > 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SheddicPath {
    pub x_endo: i128,
    pub x_exo: i128,
    pub x_redir: i128,
    pub x_open: i128,
}

impl SheddicPath {
    /// Route a committed excess once. No recalculation of incoming pressure.
    pub fn partition(
        x_shedding: i128,
        endo_cap: i128,
        redir_cap: i128,
        between_adm: u8,
    ) -> Result<Self, CutFailure> {
        if x_shedding < 0 || endo_cap < 0 || redir_cap < 0 || between_adm > 1 {
            return Err(CutFailure::InvalidInput);
        }
        // Preserve the existing runtime partition, including the reserved open unit.
        let x_endo = x_shedding.min(endo_cap);
        let rem = x_shedding - x_endo;
        let x_redir = if between_adm == 1 {
            rem.min(redir_cap)
        } else {
            0
        };
        let rest = rem - x_redir;
        let x_open = rest.min(1);
        let shed_path = SheddicPath {
            x_endo,
            x_exo: rest - x_open,
            x_redir,
            x_open,
        };
        Ok(shed_path)
    }
    pub const ZERO: Self = Self {
        x_endo: 0,
        x_exo: 0,
        x_redir: 0,
        x_open: 0,
    };

    #[inline]
    pub const fn total(&self) -> i128 {
        self.x_endo + self.x_exo + self.x_redir + self.x_open
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebalanceConfig {
    pub window_width: i128,
    pub c_close: i128,
    pub endo_cap: i128,
    pub redir_cap: i128,
    pub between_adm: u8,
    pub gain_g: i128,
    pub period_p: i128,
    pub ring_capacity: usize,
}

/// Complete record for a single cut `k` in a continuous boundary-hit rebalancing loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebalanceCutRecord {
    pub cut_k: usize,
    pub incoming_active: i128,
    pub overhang_carried_in: i128,
    pub rho_d_effective: i128,
    pub rho_omega_clipped: i128,
    pub pressure_p: i128,
    pub overhang_q_out: i128,
    pub delta_close: i128,
    pub x_shedding: i128,
    pub shed_path: SheddicPath,
    pub r_e_retained: i128,
    pub j_k: ExactFrac,
    pub j_k_plus_1: ExactFrac,
    pub lifted_envelope_digest: Option<u64>,
    pub lift_index: Option<usize>,
    pub phi_recurrent: i128,
    pub phi_independent: i128,
    pub conserved_3a: bool,
    pub shed_conserved: bool,
}

#[derive(Debug, Clone)]
pub struct RebalanceSessionReport {
    /// None only when every requested cut committed.
    pub stopped: Option<StoppedCut>,
    /// Indexed by the same ordinal as lifted_envelopes, never by digest alone.
    pub lift_links: Vec<LiftLink>,
    pub cuts: Vec<RebalanceCutRecord>,
    pub spsc_enqueued: u64,
    pub spsc_dequeued: u64,
    pub spsc_backpressure_stalls: u64,
    pub lifted_envelopes: Vec<FoldedEnvelope>,
    pub all_conserved: bool,
    pub overhang_carried_forward: bool,
    pub flow_rebalanced_at_k_plus_1: bool,
    pub not_self_pre_digest: u64,
    pub not_self_post_digest: u64,
    pub not_self_leaks: usize,
}

/// Drive a continuous multi-cut boundary-hit rebalancing session fed via a real move-only
/// `SpscBetweenRing` (`/between/inject`), measuring a real unmounted `NOT-SELF` `SelfOwner`
/// before and after execution.
pub fn run_rebalance_session(
    cfg: RebalanceConfig,
    incoming_per_cut: &[i128],
    burst_inject_count: usize,
) -> RebalanceSessionReport {
    let mut not_self = SelfOwner::new(ScopeId::new(999), OctalAnchor::new(999));
    run_rebalance_session_with_not_self(cfg, incoming_per_cut, burst_inject_count, &mut not_self)
}

/// Drive a continuous rebalancing session while auditing a caller-supplied unmounted `NOT-SELF`
/// `SelfOwner` before vs. after the burst (allows falsifier F2(b) to verify real leak detection).
pub fn run_rebalance_session_with_not_self(
    cfg: RebalanceConfig,
    incoming_per_cut: &[i128],
    burst_inject_count: usize,
    not_self_owner: &mut SelfOwner,
) -> RebalanceSessionReport {
    run_session(
        cfg,
        incoming_per_cut,
        burst_inject_count,
        not_self_owner,
        |_| {},
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutFailure {
    InvalidBoundary,
    InvalidInput,
    Capacity,
    Arithmetic(ArithmeticError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoppedCut {
    pub cut_k: usize,
    pub reason: CutFailure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiftLink {
    pub source_cut: usize,
    pub fold_cut: i64,
    pub previous: Option<usize>,
    /// Offset of this lift's first atom within the current bounded segment.
    pub start: usize,
}

/// Position of the next numerical route read. It never selects an AFC step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheddicCursor {
    cfg: RebalanceConfig,
    cut: usize,
    overhang_units: i128,
    flow: ExactFrac,
}

impl SheddicCursor {
    pub fn new(cfg: RebalanceConfig) -> Result<Self, CutFailure> {
        if cfg.window_width <= 0
            || cfg.c_close < 0
            || cfg.endo_cap < 0
            || cfg.redir_cap < 0
            || cfg.period_p <= 0
            || cfg.between_adm > 1
            || cfg.ring_capacity == 0
        {
            return Err(CutFailure::InvalidBoundary);
        }
        Ok(Self {
            cfg,
            cut: 0,
            overhang_units: 0,
            flow: ExactFrac::ZERO,
        })
    }

    /// Advance exactly once on supplied cut evidence. No history scan, lift,
    /// identity assignment, event selection or mutation on failure.
    pub fn advance(&mut self, raw: i128, injected: i128) -> Result<RebalanceCutRecord, CutFailure> {
        let cfg = self.cfg;
        let overflow = CutFailure::Arithmetic(ArithmeticError::Overflow);
        if raw < 0 || injected < 0 {
            return Err(CutFailure::InvalidInput);
        }
        let cut_k = self.cut.checked_add(1).ok_or(overflow)?;
        let incoming_active = raw.checked_add(injected).ok_or(overflow)?;
        let overhang_carried_in = self.overhang_units;
        let rho_d_effective = incoming_active
            .checked_add(overhang_carried_in)
            .ok_or(overflow)?;
        let rho_omega_clipped = rho_d_effective.min(cfg.window_width);
        let total = rho_d_effective.checked_mul(3).ok_or(overflow)?;
        let pressure_p = 3 * rho_omega_clipped;
        let overhang_q_out = total - pressure_p;
        let delta_close = pressure_p - cfg.c_close;
        let x_shedding = delta_close.max(0);
        let shed_path =
            SheddicPath::partition(x_shedding, cfg.endo_cap, cfg.redir_cap, cfg.between_adm)?;
        let x_redir = shed_path.x_redir;
        let phi_recurrent = rho_omega_clipped.checked_add(x_redir).ok_or(overflow)?;
        let phi_independent = raw.min(cfg.window_width);
        let r_e_retained = phi_recurrent - phi_independent;
        let j_k = self.flow;
        let j_k_plus_1 =
            try_step_flow_rebalance(j_k, delta_close, cfg.gain_g, r_e_retained, cfg.period_p)
                .map_err(CutFailure::Arithmetic)?;
        self.overhang_units = overhang_q_out / 3;
        self.flow = j_k_plus_1;
        self.cut = cut_k;
        Ok(RebalanceCutRecord {
            cut_k,
            incoming_active,
            overhang_carried_in,
            rho_d_effective,
            rho_omega_clipped,
            pressure_p,
            overhang_q_out,
            delta_close,
            x_shedding,
            shed_path,
            r_e_retained,
            j_k,
            j_k_plus_1,
            phi_recurrent,
            phi_independent,
            lifted_envelope_digest: None,
            lift_index: None,
            conserved_3a: pressure_p + overhang_q_out == total,
            shed_conserved: shed_path.total() == x_shedding,
        })
    }
}

/// Test workload only. Reserve space for its *entire* already specified packet.
/// Live topology input never enters this helper. Always preserve the last fold
/// before clearing the working segment and never split an operation at rollover.
fn fixture_packet(
    node: &mut BlindNode,
    trace: &mut CommitTrace,
    adm: &BoundaryAdmissibility,
    ax: Q4Axis,
) -> Result<(FoldedEnvelope, usize), CutFailure> {
    let cap = CutFailure::Capacity;
    let atoms = 3usize;
    let events = atoms + 1;
    if node.cut.checked_add(events as i64).is_none()
        || adm.adm_e4[ax.index()] != 1
        || adm.adm_hinge != 1
    {
        return Err(cap);
    }
    if MAX_CARRIER_LEN - node.carrier.len() < atoms || MAX_TRACE_EVENTS - trace.len() < events {
        node.rollover_working_buffers(trace);
    }
    let start = node.carrier.len();
    if node.step_edge(adm, ax, LocalContrast::Pos, trace) != StepOutcome::Committed
        || node.step_hinge(adm, HingeZero, trace) != StepOutcome::Committed
        || node.step_edge(adm, ax, LocalContrast::Neg, trace) != StepOutcome::Committed
    {
        return Err(cap);
    }
    node.fold_up(trace).map(|env| (env, start)).ok_or(cap)
}

fn run_session(
    cfg: RebalanceConfig,
    incoming_per_cut: &[i128],
    burst_inject_count: usize,
    not_self_owner: &SelfOwner,
    mut committed: impl FnMut(&RebalanceCutRecord),
) -> RebalanceSessionReport {
    let not_self_before = NotSelfSnapshot::capture(not_self_owner);
    let sa = ScopeId::new(50);
    let sb = ScopeId::new(51);
    let adm = BoundaryAdmissibility::UNIFORM_OPEN;
    // Only actual packets need space. The declared limit still controls backpressure.
    let mut queue = None;
    let mut producer = BlindNode::blank(sa, OctalAnchor::new(50));
    let mut prod_trace = CommitTrace::new();
    let mut lift_node = BlindNode::blank(sb, OctalAnchor::new(51));
    let mut lift_trace = CommitTrace::new();
    let mut cuts = Vec::new();
    let mut lifted_envelopes = Vec::new();
    let mut lift_links = Vec::new();

    let result = (|| -> Result<(), CutFailure> {
        let mut state = SheddicCursor::new(cfg)?;
        // Three atoms and one fold are committed by each producer input.
        // Reject an unrepresentable burst before allocating or consuming it.
        if (burst_inject_count as u128) > (i64::MAX as u128) / 4 {
            return Err(CutFailure::Capacity);
        }
        queue = SpscBetweenRing::try_new(cfg.ring_capacity.min(burst_inject_count).max(1));
        let ring = queue.as_mut().ok_or(CutFailure::Capacity)?;
        for i in 0..burst_inject_count {
            let (envelope, _) =
                fixture_packet(&mut producer, &mut prod_trace, &adm, Q4Axis::ALL[i % 4])?;
            let pkt = BetweenPacket {
                from_scope: sa,
                to_scope: sb,
                emit_cut: producer.cut,
                envelope,
            };
            match ring.try_push(pkt) {
                Ok(()) | Err(NamespaceError::BackpressureRingFull { .. }) => {}
                Err(_) => return Err(CutFailure::Capacity),
            }
        }

        for (idx, &raw) in incoming_per_cut.iter().enumerate() {
            let bonus = ring.front().map_or(0, |pkt| {
                i128::from(pkt.envelope.inner_carrier.ledger_counts().active_total()).min(2)
            });
            let mut trial = state;
            let mut row = trial.advance(raw, bonus)?;
            if row.shed_path.x_exo > 0 {
                let (env, start) =
                    fixture_packet(&mut lift_node, &mut lift_trace, &adm, Q4Axis::ALL[idx % 4])?;
                let index = lifted_envelopes.len();
                row.lifted_envelope_digest = Some(env.cert_digest);
                row.lift_index = Some(index);
                lift_links.push(LiftLink {
                    source_cut: row.cut_k,
                    fold_cut: env.fold_cut,
                    previous: index.checked_sub(1),
                    start,
                });
                lifted_envelopes.push(env);
            }
            if !ring.is_empty() {
                ring.try_pop().map_err(|_| CutFailure::Capacity)?;
            }
            state = trial;
            cuts.push(row);
            committed(&cuts[idx]);
        }
        Ok(())
    })();
    let stopped = result.err().map(|reason| StoppedCut {
        cut_k: cuts.len() + 1,
        reason,
    });
    let all_conserved =
        stopped.is_none() && cuts.iter().all(|c| c.conserved_3a && c.shed_conserved);
    let overhang_carried_forward = cuts.iter().any(|c| c.overhang_carried_in > 0);
    let flow_rebalanced_at_k_plus_1 = cuts.iter().any(|c| c.j_k_plus_1 != c.j_k);
    let not_self_after = NotSelfSnapshot::capture(not_self_owner);
    let not_self_leaks = measure_not_self_leaks(not_self_owner, not_self_before);

    RebalanceSessionReport {
        stopped,
        lift_links,
        cuts,
        spsc_enqueued: queue.as_ref().map_or(0, SpscBetweenRing::enqueued_total),
        spsc_dequeued: queue.as_ref().map_or(0, SpscBetweenRing::dequeued_total),
        spsc_backpressure_stalls: queue
            .as_ref()
            .map_or(0, SpscBetweenRing::backpressure_stalls),
        lifted_envelopes,
        all_conserved,
        overhang_carried_forward,
        flow_rebalanced_at_k_plus_1,
        not_self_pre_digest: not_self_before.trace_digest,
        not_self_post_digest: not_self_after.trace_digest,
        not_self_leaks,
    }
}

#[inline]
const fn mix_u64(mut h: u64, v: u64) -> u64 {
    h ^= v;
    h.wrapping_mul(0x100000001b3)
}

/// Complete report for a multi-cut streaming curling-loop collision workload with native
/// `TurnstileEvent` outer-octave folding, continuous `SheddicPath` / `Q^D` / `r_e -> J_{k+1}`
/// rebalancing, and passive write-only `/observe/*` telemetry (`V04 = 304`).
#[derive(Debug, Clone)]
pub struct StreamingWorkloadReport {
    pub rebalance: RebalanceSessionReport,
    pub impact_adm: u8,
    pub impact_deliveries_total: u32,
    pub outer_carrier: OrderedCarrier,
    pub outer_trace: CommitTrace,
    pub last_inner_envelope: FoldedEnvelope,
    pub last_inner_carrier: OrderedCarrier,
    pub producer_digest: u64,
    pub observe_lines_written: usize,
    pub observe_sample: Vec<String>,
}

/// Run a streaming curling-loop collision workload across two persistent owners (`owner_p1`,
/// `owner_p2`) coupled over `/between/impact` (`BetweenChannel`) feeding an outer-octave
/// `SelfOwner` strictly through native `TurnstileEvent` / `step_octave_turnstile` arrivals
/// (zero `if impact_deliveries == 2` gating), while executing continuous boundary-hit
/// rebalancing (`Q^D`, `r_e -> J_{k+1}`, `SheddicPath`, `Fold↑ Lift -> Close`) and writing
/// passive write-only telemetry to `/observe/sheddic`.
///
/// `producer_digest` depends exclusively on Stratum-0/producer state and NEVER reads
/// `/observe/*`, enforcing `digest_on === digest_off === digest_swap` (`V04 = 304`).
pub fn run_streaming_collision_workload(
    cfg: RebalanceConfig,
    incoming_per_cut: &[i128],
    burst_inject_count: usize,
    impact_adm: u8,
    observe_enabled: bool,
    observe_swap: bool,
) -> StreamingWorkloadReport {
    run_streaming_observed(
        cfg,
        incoming_per_cut,
        burst_inject_count,
        impact_adm,
        observe_enabled,
        observe_swap,
        |_, _, _, _, _, _| {},
    )
}

/// Read the original prepared workload as it commits. The two input streams
/// remain independent. No observable or callback selects a transition.
/// Fixture 15 regression only. Both E1 axes and the input steps are its
/// prepared controls. Live callers supply explicit ports through mapped.
pub fn run_streaming_observed(
    cfg: RebalanceConfig,
    incoming_per_cut: &[i128],
    burst_inject_count: usize,
    impact_adm: u8,
    observe_enabled: bool,
    observe_swap: bool,
    mut visit: impl FnMut(
        &RebalanceCutRecord,
        &SelfOwner,
        &SelfOwner,
        &SelfOwner,
        Option<&TurnstileEvent>,
        Option<&TurnstileEvent>,
    ),
) -> StreamingWorkloadReport {
    let s1 = ScopeId::new(141);
    let s2 = ScopeId::new(142);
    let s_outer = ScopeId::new(140);
    let adm = BoundaryAdmissibility::UNIFORM_OPEN;
    let mut owner_p1 = SelfOwner::new(s1, OctalAnchor::new(141));
    let mut owner_p2 = SelfOwner::new(s2, OctalAnchor::new(142));
    let mut outer_owner = SelfOwner::new(s_outer, OctalAnchor::new(140));
    let mut impact_ch = BetweenChannel::new(s1, s2, impact_adm & 1);

    let mut last_inner_carrier = OrderedCarrier::empty();
    let mut last_inner_envelope = FoldedEnvelope {
        scope: s1,
        anchor: OctalAnchor::new(141),
        origin_vertex: afc_core::Q4Vertex::ORIGIN,
        end_vertex: afc_core::Q4Vertex::ORIGIN,
        incoming: afc_core::IncomingEdge::Root,
        fold_cut: 0,
        dwell_m: 0,
        inner_carrier: OrderedCarrier::empty(),
        cert_digest: 0,
    };

    let mut observe_log: Vec<String> = Vec::new();
    let mut producer_digest: u64 = 0xcbf29ce484222325;

    let outside = SelfOwner::new(ScopeId::new(999), OctalAnchor::new(999));
    let rebalance = run_session(
        cfg,
        incoming_per_cut,
        burst_inject_count,
        &outside,
        |cut_rec| {
            let idx = cut_rec.cut_k - 1;
            owner_p1.rollover_cycle_in_place(s1).unwrap();
            owner_p2.rollover_cycle_in_place(s2).unwrap();

            let ax1 = Q4Axis::ALL[idx % 4];
            let ax2 = Q4Axis::ALL[(idx + 1) % 4];

            owner_p1
                .step_edge(s1, &adm, ax1, LocalContrast::Pos)
                .unwrap();
            owner_p1.step_hinge(s1, &adm, HingeZero).unwrap();
            owner_p1
                .step_edge(s1, &adm, ax1, LocalContrast::Neg)
                .unwrap();

            owner_p2
                .step_edge(s2, &adm, ax2, LocalContrast::Pos)
                .unwrap();
            owner_p2.step_hinge(s2, &adm, HingeZero).unwrap();
            owner_p2
                .step_edge(s2, &adm, ax2, LocalContrast::Neg)
                .unwrap();

            last_inner_carrier = owner_p1.node().carrier;
            let pkt12 = owner_p1.fold_for_between(s1, s2).unwrap().unwrap();
            let pkt21 = owner_p2.fold_for_between(s2, s1).unwrap().unwrap();
            last_inner_envelope = pkt12.envelope;

            // Real /between/impact packet arrival drives the outer octave turnstile natively
            let evt1 = match impact_ch.send_a_to_b(&owner_p1, pkt12) {
                Ok(()) => {
                    let recv = impact_ch.recv_at_b(&mut owner_p2).unwrap();
                    Some(TurnstileEvent {
                        from_scope: recv.from_scope,
                        to_scope: recv.to_scope,
                        envelope: recv.envelope,
                        axis: Q4Axis::E1,
                    })
                }
                Err(BetweenError::BoundaryClosed) => None,
                Err(other) => panic!("unexpected streaming /between/impact error: {:?}", other),
            };

            let evt2 = match impact_ch.send_b_to_a(&owner_p2, pkt21) {
                Ok(()) => {
                    let recv = impact_ch.recv_at_a(&mut owner_p1).unwrap();
                    Some(TurnstileEvent {
                        from_scope: recv.from_scope,
                        to_scope: recv.to_scope,
                        envelope: recv.envelope,
                        axis: Q4Axis::E1,
                    })
                }
                Err(BetweenError::BoundaryClosed) => None,
                Err(other) => panic!("unexpected streaming /between/impact error: {:?}", other),
            };

            // Roll over outer working buffer in place each cut so arbitrarily long streams stay flat-bounded
            outer_owner.rollover_cycle_in_place(s_outer).unwrap();
            let _ = outer_owner.step_octave_turnstile(s_outer, &adm, evt1.as_ref());
            let _ = outer_owner.step_octave_turnstile(s_outer, &adm, evt2.as_ref());

            // Mix purely producer-side deterministic state (NEVER reads observe_log!)
            producer_digest = mix_u64(producer_digest, cut_rec.cut_k as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.pressure_p as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.overhang_q_out as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.shed_path.x_endo as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.shed_path.x_exo as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.shed_path.x_redir as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.shed_path.x_open as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.j_k_plus_1.num as u64);
            producer_digest = mix_u64(producer_digest, cut_rec.j_k_plus_1.den as u64);
            producer_digest = mix_u64(producer_digest, impact_ch.delivered_total() as u64);
            producer_digest = mix_u64(producer_digest, outer_owner.node().cut as u64);

            // Passive write-only /observe/sheddic sink (V04 = 304)
            if observe_enabled {
                let line = if observe_swap {
                    format!(
                        "ALT|k={}|Q={}|J={}/{}|shed={}:{}:{}:{}|deliv={}",
                        cut_rec.cut_k,
                        cut_rec.overhang_q_out,
                        cut_rec.j_k_plus_1.num,
                        cut_rec.j_k_plus_1.den,
                        cut_rec.shed_path.x_endo,
                        cut_rec.shed_path.x_exo,
                        cut_rec.shed_path.x_redir,
                        cut_rec.shed_path.x_open,
                        impact_ch.delivered_total(),
                    )
                } else {
                    format!(
                    "cut={} Q_out={} r_e={} J_next={}/{} X_endo={} X_exo={} X_redir={} X_open={} impact_deliv={}",
                    cut_rec.cut_k,
                    cut_rec.overhang_q_out,
                    cut_rec.r_e_retained,
                    cut_rec.j_k_plus_1.num,
                    cut_rec.j_k_plus_1.den,
                    cut_rec.shed_path.x_endo,
                    cut_rec.shed_path.x_exo,
                    cut_rec.shed_path.x_redir,
                    cut_rec.shed_path.x_open,
                    impact_ch.delivered_total(),
                )
                };
                observe_log.push(line);
            }
            visit(
                cut_rec,
                &owner_p1,
                &owner_p2,
                &outer_owner,
                evt1.as_ref(),
                evt2.as_ref(),
            );
        },
    );

    producer_digest = mix_u64(producer_digest, outer_owner.trace_digest());
    let observe_lines_written = observe_log.len();
    let observe_sample = observe_log.into_iter().take(4).collect();

    StreamingWorkloadReport {
        rebalance,
        impact_adm: impact_adm & 1,
        impact_deliveries_total: impact_ch.delivered_total(),
        outer_carrier: outer_owner.node().carrier,
        outer_trace: *outer_owner.trace(),
        last_inner_envelope,
        last_inner_carrier,
        producer_digest,
        observe_lines_written,
        observe_sample,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_rebalancing_triggers_overhang_sheddic_fold_and_backpressure() {
        let cfg = RebalanceConfig {
            window_width: 6,
            c_close: 12,
            endo_cap: 2,
            redir_cap: 2,
            between_adm: 1,
            gain_g: 2,
            period_p: 3,
            ring_capacity: 2,
        };
        let rep = run_rebalance_session(cfg, &[8, 5, 4], 5);
        assert!(rep.all_conserved);
        assert!(rep.overhang_carried_forward);
        assert!(rep.flow_rebalanced_at_k_plus_1);
        assert!(rep.spsc_backpressure_stalls >= 3);
        assert!(!rep.lifted_envelopes.is_empty());
        assert_eq!(rep.not_self_leaks, 0);
        assert_eq!(rep.not_self_pre_digest, rep.not_self_post_digest);
    }

    #[test]
    fn falsifier_f2_exact_rational_q_k_and_real_not_self_leak_detection() {
        // F2(a): J_1 = 2/3 (den > 1) -> exact J_2 = 2/3 + (0 + (-2/3) + 0)/3 = 4/9
        // Dropping j_k.den would produce 2/3 + (-2)/3 = 0/1 != 4/9.
        let j1 = step_flow_rebalance(ExactFrac::ZERO, 2, 0, 0, 3);
        assert_eq!(j1, ExactFrac::new(2, 3));
        let j2 = step_flow_rebalance(j1, 0, 0, 0, 3);
        assert_eq!(j2, ExactFrac::new(4, 9));

        // F2(b): Synthetic mutation of an unmounted NOT-SELF owner MUST report not_self_leaks > 0
        let ns_scope = ScopeId::new(999);
        let mut not_self = SelfOwner::new(ns_scope, OctalAnchor::new(999));
        let before = NotSelfSnapshot::capture(&not_self);
        assert_eq!(measure_not_self_leaks(&not_self, before), 0);
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;
        let _ = not_self
            .step_edge(ns_scope, &adm, Q4Axis::E1, LocalContrast::Pos)
            .unwrap();
        assert!(measure_not_self_leaks(&not_self, before) > 0);
    }

    #[test]
    fn streaming_collision_workload_v04_observe_invariance_and_native_turnstile() {
        let cfg = RebalanceConfig {
            window_width: 6,
            c_close: 12,
            endo_cap: 2,
            redir_cap: 2,
            between_adm: 1,
            gain_g: 2,
            period_p: 3,
            ring_capacity: 2,
        };
        let cuts = [8, 6, 7, 5, 9, 4, 8, 5];
        let on = run_streaming_collision_workload(cfg, &cuts, 6, 1, true, false);
        let off = run_streaming_collision_workload(cfg, &cuts, 6, 1, false, false);
        let swap = run_streaming_collision_workload(cfg, &cuts, 6, 1, true, true);
        let closed = run_streaming_collision_workload(cfg, &cuts, 6, 0, true, false);

        assert_eq!(on.producer_digest, off.producer_digest);
        assert_eq!(on.producer_digest, swap.producer_digest);
        assert_eq!(on.observe_lines_written, cuts.len());
        assert_eq!(off.observe_lines_written, 0);
        assert_eq!(swap.observe_lines_written, cuts.len());
        assert!(on.rebalance.all_conserved);
        assert_eq!(on.impact_deliveries_total, (cuts.len() * 2) as u32);
        assert_eq!(closed.impact_deliveries_total, 0);
        assert_eq!(closed.outer_trace.len(), 0);
    }
}

#[cfg(test)]
mod refusal_tests {
    use super::*;
    #[test]
    fn refused_route_leaves_injection_and_feedback_unspent() {
        let cfg = RebalanceConfig {
            window_width: 6,
            c_close: 12,
            endo_cap: 2,
            redir_cap: 2,
            between_adm: 1,
            gain_g: 2,
            period_p: 3,
            ring_capacity: 2,
        };
        let mut state = SheddicCursor::new(cfg).unwrap();
        let start = state;
        assert_eq!(state.advance(-1, 0), Err(CutFailure::InvalidInput));
        assert_eq!(start, state);
        assert_eq!(
            state.advance(i128::MAX, 2),
            Err(CutFailure::Arithmetic(ArithmeticError::Overflow))
        );
        assert_eq!(start, state);
        let r = run_rebalance_session(cfg, &[6, i128::MAX, 6], 3);
        assert_eq!(r.cuts.len(), 1);
        assert_eq!(
            (r.spsc_enqueued, r.spsc_dequeued, r.spsc_backpressure_stalls),
            (2, 1, 1)
        );
        assert_eq!(
            r.stopped,
            Some(StoppedCut {
                cut_k: 2,
                reason: CutFailure::Arithmetic(ArithmeticError::Overflow)
            })
        );
        assert!(!r.all_conserved);
        assert!(SpscBetweenRing::try_new(usize::MAX).is_none());
        assert!(SpscBetweenRing::try_new(0).is_none());
        #[cfg(target_pointer_width = "64")]
        {
            let huge = run_rebalance_session(cfg, &[1], usize::MAX);
            assert_eq!(huge.stopped.unwrap().reason, CutFailure::Capacity);
            assert!(huge.cuts.is_empty());
            assert_eq!(huge.spsc_enqueued, 0);
        }
        let mut invalid = cfg;
        invalid.ring_capacity = 0;
        assert_eq!(
            SheddicCursor::new(invalid),
            Err(CutFailure::InvalidBoundary)
        );
    }
}
