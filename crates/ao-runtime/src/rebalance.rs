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
    SelfOwner, TurnstileEvent,
};

use crate::namespace::{NamespaceError, SpscBetweenRing};

/// Exact reduced integer fraction (`i128` numerator, positive `i128` denominator).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExactFrac {
    pub num: i128,
    pub den: i128,
}

impl ExactFrac {
    pub const ZERO: Self = Self { num: 0, den: 1 };

    pub const fn from_int(n: i128) -> Self {
        Self { num: n, den: 1 }
    }

    pub fn new(mut num: i128, mut den: i128) -> Self {
        assert!(den != 0);
        if den < 0 {
            num = -num;
            den = -den;
        }
        if num == 0 {
            return Self::ZERO;
        }
        let g = gcd(num.unsigned_abs(), den.unsigned_abs()) as i128;
        Self {
            num: num / g,
            den: den / g,
        }
    }

    pub fn neg(self) -> Self {
        Self::new(-self.num, self.den)
    }

    pub fn add(self, rhs: Self) -> Self {
        Self::new(self.num * rhs.den + rhs.num * self.den, self.den * rhs.den)
    }

    pub fn div_int(self, divisor: i128) -> Self {
        assert!(divisor != 0);
        Self::new(self.num, self.den * divisor)
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    if a == 0 { 1 } else { a }
}

/// Exact rational next-cut realized flow shift:
/// `J_{k+1} = J_k + (A_k + q_k + g * r_e) / p`, where mindful damping `q_k = -J_k`
/// preserves the full exact rational denominator `j_k.den` (never dropping `.den`).
pub fn step_flow_rebalance(
    j_k: ExactFrac,
    a_k: i128,
    gain_g: i128,
    r_e_retained: i128,
    period_p: i128,
) -> ExactFrac {
    let q_k = ExactFrac::new(-j_k.num, j_k.den);
    let num_frac = ExactFrac::from_int(a_k + gain_g * r_e_retained).add(q_k);
    let delta_j = num_frac.div_int(period_p.max(1));
    j_k.add(delta_j)
}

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
    pub conserved_3a: bool,
    pub shed_conserved: bool,
}

#[derive(Debug, Clone)]
pub struct RebalanceSessionReport {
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
    let not_self_before = NotSelfSnapshot::capture(not_self_owner);

    let sa = ScopeId::new(50);
    let sb = ScopeId::new(51);
    let adm = BoundaryAdmissibility::UNIFORM_OPEN;
    let mut ring = SpscBetweenRing::new(cfg.ring_capacity);

    // Exercise live SPSC /between/inject ring burst until backpressure triggers cleanly
    let mut producer = BlindNode::blank(sa, OctalAnchor::new(50));
    let mut prod_trace = CommitTrace::new();
    for i in 0..burst_inject_count {
        let ax = Q4Axis::ALL[i % 4];
        let _ = producer.step_edge(&adm, ax, LocalContrast::Pos, &mut prod_trace);
        let _ = producer.step_hinge(&adm, HingeZero, &mut prod_trace);
        let _ = producer.step_edge(&adm, ax, LocalContrast::Neg, &mut prod_trace);
        let env = producer.fold_up(&mut prod_trace).unwrap();
        let pkt = BetweenPacket {
            from_scope: sa,
            to_scope: sb,
            emit_cut: producer.cut,
            envelope: env,
        };
        match ring.try_push(pkt) {
            Ok(()) => {}
            Err(NamespaceError::BackpressureRingFull { .. }) => {
                // Clean backpressure stall outside active cut; zero heap spill!
            }
            Err(other) => panic!("unexpected SPSC error: {:?}", other),
        }
    }

    let mut cuts = Vec::with_capacity(incoming_per_cut.len());
    let mut lifted_envelopes = Vec::new();
    let mut carried_overhang_units: i128 = 0;
    let mut j_current = ExactFrac::ZERO;
    let mut lift_node = BlindNode::blank(sb, OctalAnchor::new(51));
    let mut lift_trace = CommitTrace::new();

    for (idx, &raw_in) in incoming_per_cut.iter().enumerate() {
        // Pull at most 1 move-only injected packet per cut from /between/inject
        let injected_bonus: i128 = match ring.try_pop() {
            Ok(pkt) => {
                let active = pkt.envelope.inner_carrier.ledger_counts().active_total() as i128;
                active.min(2)
            }
            Err(NamespaceError::ChannelEmpty) => 0,
            Err(other) => panic!("unexpected SPSC pop error: {:?}", other),
        };

        let incoming_active = raw_in + injected_bonus;
        let overhang_in = carried_overhang_units;
        let rho_d_eff = incoming_active + overhang_in;
        let rho_omega = rho_d_eff.min(cfg.window_width);
        let pressure_p = 3 * rho_omega;
        let overhang_q_out = 3 * (rho_d_eff - rho_omega);
        let conserved_3a = pressure_p + overhang_q_out == 3 * rho_d_eff;

        let delta_close = pressure_p - cfg.c_close;
        let x_shed = delta_close.max(0);

        // Deterministic SheddicPath partitioning (strictly inside mounted boundaries; 0 NOT-SELF leak)
        let mut rem = x_shed;
        let x_endo = rem.min(cfg.endo_cap);
        rem -= x_endo;
        let x_redir = if (cfg.between_adm & 1) == 1 {
            let r = rem.min(cfg.redir_cap);
            rem -= r;
            r
        } else {
            0
        };
        let x_exo = if rem >= 2 {
            let ex = rem - 1;
            rem -= ex;
            ex
        } else {
            0
        };
        let x_open = rem;
        let shed_path = SheddicPath {
            x_endo,
            x_exo,
            x_redir,
            x_open,
        };
        let shed_conserved = shed_path.total() == x_shed;

        // Fold↑ (Lift -> Close) when positive X_exo lifts up one octave
        let lifted_envelope_digest = if x_exo > 0 {
            let ax = Q4Axis::ALL[idx % 4];
            let _ = lift_node.step_edge(&adm, ax, LocalContrast::Pos, &mut lift_trace);
            let _ = lift_node.step_hinge(&adm, HingeZero, &mut lift_trace);
            let _ = lift_node.step_edge(&adm, ax, LocalContrast::Neg, &mut lift_trace);
            let env = lift_node.fold_up(&mut lift_trace).unwrap();
            let d = env.cert_digest;
            lifted_envelopes.push(env);
            Some(d)
        } else {
            None
        };

        // Retained rebalancing r_e = Phi_recurrent - Phi_independent (measured strictly from cut k)
        let phi_recurrent = rho_omega + x_redir;
        let phi_independent = raw_in.min(cfg.window_width);
        let r_e_retained = phi_recurrent - phi_independent;

        // Next-cut realized flow shift strictly at k+1 using exact rational q_k = -J_k
        let j_k = j_current;
        let j_k_plus_1 =
            step_flow_rebalance(j_k, delta_close, cfg.gain_g, r_e_retained, cfg.period_p);

        // Carry pending overhang units (Q^D / 3) forward into cut k+1
        carried_overhang_units = overhang_q_out / 3;
        j_current = j_k_plus_1;

        cuts.push(RebalanceCutRecord {
            cut_k: idx + 1,
            incoming_active,
            overhang_carried_in: overhang_in,
            rho_d_effective: rho_d_eff,
            rho_omega_clipped: rho_omega,
            pressure_p,
            overhang_q_out,
            delta_close,
            x_shedding: x_shed,
            shed_path,
            r_e_retained,
            j_k,
            j_k_plus_1,
            lifted_envelope_digest,
            conserved_3a,
            shed_conserved,
        });
    }

    let all_conserved = cuts.iter().all(|c| c.conserved_3a && c.shed_conserved);
    let overhang_carried_forward = cuts.iter().any(|c| c.overhang_carried_in > 0);
    let flow_rebalanced_at_k_plus_1 = cuts.iter().any(|c| c.j_k_plus_1 != c.j_k);
    let not_self_after = NotSelfSnapshot::capture(not_self_owner);
    let not_self_leaks = measure_not_self_leaks(not_self_owner, not_self_before);

    RebalanceSessionReport {
        cuts,
        spsc_enqueued: ring.enqueued_total(),
        spsc_dequeued: ring.dequeued_total(),
        spsc_backpressure_stalls: ring.backpressure_stalls(),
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
    let rebalance = run_rebalance_session(cfg, incoming_per_cut, burst_inject_count);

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

    for (idx, cut_rec) in rebalance.cuts.iter().enumerate() {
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
    }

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
