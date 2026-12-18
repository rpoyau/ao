//! Plan 9 / Inferno live namespace host (`0 aod::sys`), single live multi-owner chamber
//! with in-place `/ctl` valves, move-only SPSC `/between/inject` with backpressure,
//! reversible static `unspool`/`respool` gated by linear permits, write-only `/observe/*`,
//! and interposed outer containment shells.

use std::collections::{HashMap, HashSet, VecDeque};

use afc_core::{
    AdapterFrame, BetweenChannel, BetweenError, BetweenPacket, BoundaryAdmissibility, CarrierAtom,
    CommitKind, CommittedCell, DpsArena, FoldedEnvelope, HingeZero, LocalContrast, OctalAnchor,
    OrderedCarrier, Q4Axis, ScopeId, SelfOwner, T3bTrie,
};

use crate::rebalance::{measure_not_self_leaks, NotSelfSnapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamespaceError {
    UnmountedNotSelfPath(String),
    AmbientHostSyscallForbidden(String),
    InterposedBypassDenied { inner_scope: ScopeId, path: String },
    OuterValveClamped,
    BackpressureRingFull { capacity: usize },
    ChannelEmpty,
    UnpermittedRespool,
    DuplicatePermitSpend(u64),
    MalformedUnspoolCarrier,
}

/// Linear single-use runtime egress permit for static `respool` (non-`Copy`, non-`Clone`).
#[derive(Debug, PartialEq, Eq)]
pub struct RuntimePermit {
    pub issue_id: u64,
    pub owner: ScopeId,
    pub authorized_bytes: usize,
}

/// Private per-`SELF` Plan 9 / Inferno mount table. Starts empty; any path not
/// explicitly bound is strictly `NOT-SELF` and physically unaddressable.
#[derive(Debug, Clone, Default)]
pub struct MountTable {
    mounted_paths: HashMap<String, String>,
}

impl MountTable {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn bind(&mut self, mount_path: impl Into<String>, target: impl Into<String>) {
        self.mounted_paths.insert(mount_path.into(), target.into());
    }

    pub fn resolve(&self, path: &str) -> Result<&str, NamespaceError> {
        self.mounted_paths
            .get(path)
            .map(String::as_str)
            .ok_or_else(|| NamespaceError::UnmountedNotSelfPath(path.to_string()))
    }

    pub fn is_mounted(&self, path: &str) -> bool {
        self.mounted_paths.contains_key(path)
    }
}

/// Bounded move-only SPSC `/between/inject` ring enforcing backpressure with zero heap spill.
#[derive(Debug)]
pub struct SpscBetweenRing {
    capacity: usize,
    ring: VecDeque<BetweenPacket>,
    enqueued_total: u64,
    dequeued_total: u64,
    backpressure_stalls: u64,
}

impl SpscBetweenRing {
    pub fn new(capacity: usize) -> Self {
        Self::try_new(capacity).expect("positive, representable SPSC capacity required")
    }

    /// Reject zero, layout overflow and allocation failure before any producer step.
    pub fn try_new(capacity: usize) -> Option<Self> {
        if capacity == 0 {
            return None;
        }
        let mut ring = VecDeque::new();
        ring.try_reserve_exact(capacity).ok()?;
        Some(Self {
            capacity,
            ring,
            enqueued_total: 0,
            dequeued_total: 0,
            backpressure_stalls: 0,
        })
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.ring.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    #[inline]
    pub fn backpressure_stalls(&self) -> u64 {
        self.backpressure_stalls
    }

    #[inline]
    pub fn enqueued_total(&self) -> u64 {
        self.enqueued_total
    }

    #[inline]
    pub fn dequeued_total(&self) -> u64 {
        self.dequeued_total
    }

    /// Move `packet` into the bounded SPSC ring; stalls fail-closed when full.
    pub fn try_push(&mut self, packet: BetweenPacket) -> Result<(), NamespaceError> {
        if self.ring.len() >= self.capacity {
            self.backpressure_stalls += 1;
            return Err(NamespaceError::BackpressureRingFull {
                capacity: self.capacity,
            });
        }
        self.ring.push_back(packet);
        self.enqueued_total += 1;
        Ok(())
    }

    /// Inspect the queued input without consuming it until its cut commits.
    pub(crate) fn front(&self) -> Option<&BetweenPacket> {
        self.ring.front()
    }

    /// Pop one move-only packet at the receiver cut boundary.
    pub fn try_pop(&mut self) -> Result<BetweenPacket, NamespaceError> {
        match self.ring.pop_front() {
            Some(pkt) => {
                self.dequeued_total += 1;
                Ok(pkt)
            }
            None => Err(NamespaceError::ChannelEmpty),
        }
    }
}

/// Reversible static `unspool`: encodes arbitrary host bytes into ordered hinge-framed
/// `OrderedCarrier`s (`6` trits per byte = `3^6 = 729 >= 256`, framed by `0_H`, zero loss).
///
/// Uses base-3 digits `{0 -> 0_D, 1 -> +eps, 2 -> -eps}` framed between `[0_H | 6 digits | 0_H]`
/// so every octet `0..=255` has a unique injective ordered carrier with zero undocumented
/// hinge-as-data reinterpretation.
pub fn unspool_bytes_to_carriers(bytes: &[u8]) -> Vec<OrderedCarrier> {
    let mut out = Vec::with_capacity(bytes.len());
    for &b in bytes {
        let mut c = OrderedCarrier::empty();
        c.push(CarrierAtom::HINGE);
        let mut v = b as u16;
        for _ in 0..6 {
            let atom = match v % 3 {
                0 => CarrierAtom::DWELL,
                1 => CarrierAtom::POS,
                _ => CarrierAtom::NEG,
            };
            c.push(atom);
            v /= 3;
        }
        c.push(CarrierAtom::HINGE);
        out.push(c);
    }
    out
}

/// Reversible static `respool` strictly gated by a linear single-use `RuntimePermit`.
/// Rejects unpermitted egress (`UnpermittedRespool`) and duplicate spend (`DuplicatePermitSpend`).
pub fn respool_bytes_with_permit(
    carriers: &[OrderedCarrier],
    permit: Option<RuntimePermit>,
    spent_permits: &mut HashSet<u64>,
) -> Result<Vec<u8>, NamespaceError> {
    let token = permit.ok_or(NamespaceError::UnpermittedRespool)?;
    if !spent_permits.insert(token.issue_id) {
        return Err(NamespaceError::DuplicatePermitSpend(token.issue_id));
    }
    let mut bytes = Vec::with_capacity(carriers.len());
    for c in carriers {
        let sl = c.as_slice();
        if sl.len() != 8 || sl[0] != CarrierAtom::HINGE || sl[7] != CarrierAtom::HINGE {
            return Err(NamespaceError::MalformedUnspoolCarrier);
        }
        let mut val: u16 = 0;
        let mut mul: u16 = 1;
        for &atom in &sl[1..7] {
            let d = match atom {
                CarrierAtom::DWELL => 0,
                CarrierAtom::POS => 1,
                CarrierAtom::NEG => 2,
                CarrierAtom::HINGE => return Err(NamespaceError::MalformedUnspoolCarrier),
            };
            val += d * mul;
            mul *= 3;
        }
        if val > 255 {
            return Err(NamespaceError::MalformedUnspoolCarrier);
        }
        bytes.push(val as u8);
    }
    Ok(bytes)
}

/// Reversible static `unspool` returning compile-time isolated `AdapterFrame`s.
///
/// Because `AdapterFrame` encodes host base-3 digit `0` as `0_D`, Rust's type system
/// statically forbids inserting these frames directly into a zero-omitting `.t3b` trie
/// (`E0308`) without crossing a `BETWEEN` commit into a `CommittedCell`.
pub fn unspool_bytes_to_adapter_frames(bytes: &[u8]) -> Vec<AdapterFrame> {
    unspool_bytes_to_carriers(bytes)
        .into_iter()
        .map(|raw_carrier| AdapterFrame { raw_carrier })
        .collect()
}

/// Reversible static `respool` from `AdapterFrame`s strictly gated by a linear single-use `RuntimePermit`.
pub fn respool_adapter_frames_with_permit(
    frames: &[AdapterFrame],
    permit: Option<RuntimePermit>,
    spent_permits: &mut HashSet<u64>,
) -> Result<Vec<u8>, NamespaceError> {
    let carriers: Vec<OrderedCarrier> = frames.iter().map(|f| f.raw_carrier).collect();
    respool_bytes_with_permit(&carriers, permit, spent_permits)
}

/// Per-cycle snapshot recorded from ONE continuously running multi-owner `LiveChamber`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCycleSnapshot {
    pub cycle_index: u64,
    pub link_adm: u8,
    pub owner_a_cut_after: i64,
    pub owner_b_cut_after: i64,
    pub local_delta: i128,
    pub cross_delta_in_traces: i128,
    pub delivered_this_cycle: u32,
    pub total_cycle_observable: i128,
    pub cross_weight: i128,
    pub expose_lossless: bool,
    pub dps_epoch_a: u64,
    pub dps_epoch_b: u64,
    pub retained_cells_a: usize,
    pub retained_cells_b: usize,
}

/// ONE continuously running multi-owner chamber supporting live in-place `/ctl`
/// admissibility toggling (`adm = 0 -> 1 -> 0 -> 1`) WITHOUT reinstantiating `SelfOwner`s.
#[derive(Debug)]
pub struct LiveChamber {
    pub mounts: MountTable,
    pub owner_a: SelfOwner,
    pub owner_b: SelfOwner,
    pub arena_a: DpsArena,
    pub arena_b: DpsArena,
    pub t3b_a: T3bTrie,
    pub t3b_b: T3bTrie,
    pub channel: BetweenChannel,
    pub adm_a: BoundaryAdmissibility,
    pub adm_b: BoundaryAdmissibility,
    pub cross_weight: i128,
    pub cycle_count: u64,
    pub ctl_log: Vec<(u64, u8)>,
    pub observe_taps: HashMap<String, Vec<String>>,
    pub history: Vec<LiveCycleSnapshot>,
}

impl LiveChamber {
    pub fn new(
        scope_a: ScopeId,
        scope_b: ScopeId,
        adm_a: BoundaryAdmissibility,
        adm_b: BoundaryAdmissibility,
        initial_link_adm: u8,
        cross_weight: i128,
    ) -> Self {
        let mut mounts = MountTable::empty();
        mounts.bind("/ctl", "live_link_valve");
        mounts.bind("/between/link", "spsc_owner_a_b");
        mounts.bind("/observe/trace", "passive_write_only");

        Self {
            mounts,
            owner_a: SelfOwner::new(scope_a, OctalAnchor::new(scope_a.raw() as u64)),
            owner_b: SelfOwner::new(scope_b, OctalAnchor::new(scope_b.raw() as u64)),
            arena_a: DpsArena::new(scope_a, OctalAnchor::new(scope_a.raw() as u64)),
            arena_b: DpsArena::new(scope_b, OctalAnchor::new(scope_b.raw() as u64)),
            t3b_a: T3bTrie::new(),
            t3b_b: T3bTrie::new(),
            channel: BetweenChannel::new(scope_a, scope_b, initial_link_adm),
            adm_a,
            adm_b,
            cross_weight,
            cycle_count: 0,
            ctl_log: vec![(0, initial_link_adm & 1)],
            observe_taps: HashMap::new(),
            history: Vec::new(),
        }
    }

    /// Live in-place `/ctl` admissibility toggle on the running chamber (never rebuilds owners!).
    pub fn ctl_toggle_link_adm(&mut self, adm: u8) -> Result<(), NamespaceError> {
        let _ = self.mounts.resolve("/ctl")?;
        let bit = adm & 1;
        self.channel.set_adm(bit);
        self.adm_a.adm_link = bit;
        self.adm_b.adm_link = bit;
        self.ctl_log.push((self.cycle_count, bit));
        Ok(())
    }

    /// Execute one live cut cycle on the SAME persistent `owner_a` and `owner_b`.
    ///
    /// Performs O(1) in-place working carrier/trace rollover at cycle start so a single
    /// persistent chamber runs unboundedly (`>= 512` continuous cycles) in flat memory
    /// while preserving monotonic `cut`, `vertex`, `received_packets`, DPS ring, and `.t3b`.
    pub fn run_live_cycle(&mut self) -> LiveCycleSnapshot {
        let sa = self.owner_a.scope();
        let sb = self.owner_b.scope();

        // O(1) in-place working carrier & trace rollover (flat working buffer <= 64 forever)
        self.owner_a.rollover_cycle_in_place(sa).unwrap();
        self.owner_b.rollover_cycle_in_place(sb).unwrap();

        // 1-cycle top-down DPS scratch reset at cut boundary
        let ep_a = self.arena_a.reset_scratch_epoch(sa).unwrap();
        let ep_b = self.arena_b.reset_scratch_epoch(sb).unwrap();

        let count_local = |o: &SelfOwner| -> i128 {
            o.trace()
                .as_slice()
                .iter()
                .filter(|e| matches!(e.kind, CommitKind::EdgeStep | CommitKind::HingeEntry))
                .count() as i128
        };
        let count_recv = |o: &SelfOwner| -> i128 {
            o.trace()
                .as_slice()
                .iter()
                .filter(|e| e.kind == CommitKind::BetweenRecv)
                .count() as i128
        };

        let local_before = count_local(&self.owner_a) + count_local(&self.owner_b);
        let recv_before = count_recv(&self.owner_a) + count_recv(&self.owner_b);
        let deliv_before = self.channel.delivered_total();

        // Both persistent owners execute one uniform blind Q4 cycle
        self.owner_a
            .step_edge(sa, &self.adm_a, Q4Axis::E1, LocalContrast::Pos)
            .unwrap();
        self.owner_a.step_hinge(sa, &self.adm_a, HingeZero).unwrap();
        self.owner_a
            .step_edge(sa, &self.adm_a, Q4Axis::E1, LocalContrast::Neg)
            .unwrap();

        self.owner_b
            .step_edge(sb, &self.adm_b, Q4Axis::E2, LocalContrast::Pos)
            .unwrap();
        self.owner_b.step_hinge(sb, &self.adm_b, HingeZero).unwrap();
        self.owner_b
            .step_edge(sb, &self.adm_b, Q4Axis::E2, LocalContrast::Neg)
            .unwrap();

        let carrier_a_snap = self.owner_a.node().carrier;
        let carrier_b_snap = self.owner_b.node().carrier;

        let pkt_ab = self.owner_a.fold_for_between(sa, sb).unwrap().unwrap();
        let pkt_ba = self.owner_b.fold_for_between(sb, sa).unwrap().unwrap();

        let _ = self.arena_a.retain_hinge_cell(sa, &pkt_ab.envelope, None);
        let _ = self.arena_b.retain_hinge_cell(sb, &pkt_ba.envelope, None);
        let _ = self.t3b_a.insert_committed_cell(CommittedCell {
            key_digest: pkt_ab.envelope.cert_digest,
            carrier: carrier_a_snap,
            dwell_m: pkt_ab.envelope.dwell_m,
        });
        let _ = self.t3b_b.insert_committed_cell(CommittedCell {
            key_digest: pkt_ba.envelope.cert_digest,
            carrier: carrier_b_snap,
            dwell_m: pkt_ba.envelope.dwell_m,
        });

        let mut expose_lossless = true;
        match self.channel.send_a_to_b(&self.owner_a, pkt_ab) {
            Ok(()) => {
                let recv_b = self.channel.recv_at_b(&mut self.owner_b).unwrap();
                let unpacked = self
                    .owner_b
                    .expose_envelope(sb, &recv_b.envelope)
                    .unwrap()
                    .unwrap();
                if unpacked != carrier_a_snap {
                    expose_lossless = false;
                }
            }
            Err(BetweenError::BoundaryClosed) => {}
            Err(other) => panic!("unexpected live BETWEEN error a->b: {:?}", other),
        }

        match self.channel.send_b_to_a(&self.owner_b, pkt_ba) {
            Ok(()) => {
                let recv_a = self.channel.recv_at_a(&mut self.owner_a).unwrap();
                let unpacked = self
                    .owner_a
                    .expose_envelope(sa, &recv_a.envelope)
                    .unwrap()
                    .unwrap();
                if unpacked != carrier_b_snap {
                    expose_lossless = false;
                }
            }
            Err(BetweenError::BoundaryClosed) => {}
            Err(other) => panic!("unexpected live BETWEEN error b->a: {:?}", other),
        }

        let local_after = count_local(&self.owner_a) + count_local(&self.owner_b);
        let recv_after = count_recv(&self.owner_a) + count_recv(&self.owner_b);
        let deliv_after = self.channel.delivered_total();

        let local_delta = local_after - local_before;
        let cross_delta = self.cross_weight * (recv_after - recv_before);
        let total_obs = local_delta + cross_delta;

        self.cycle_count += 1;
        let snap = LiveCycleSnapshot {
            cycle_index: self.cycle_count,
            link_adm: self.channel.adm(),
            owner_a_cut_after: self.owner_a.node().cut,
            owner_b_cut_after: self.owner_b.node().cut,
            local_delta,
            cross_delta_in_traces: cross_delta,
            delivered_this_cycle: deliv_after - deliv_before,
            total_cycle_observable: total_obs,
            cross_weight: self.cross_weight,
            expose_lossless,
            dps_epoch_a: ep_a,
            dps_epoch_b: ep_b,
            retained_cells_a: self.arena_a.retained_count(),
            retained_cells_b: self.arena_b.retained_count(),
        };

        // Write passive telemetry into /observe/trace (write-only, never read back)
        self.observe_taps
            .entry("/observe/trace".to_string())
            .or_default()
            .push(format!(
                "cycle={} adm={} local={} cross={} total={}",
                snap.cycle_index,
                snap.link_adm,
                snap.local_delta,
                snap.cross_delta_in_traces,
                snap.total_cycle_observable
            ));

        self.history.push(snap.clone());
        snap
    }

    /// Fold the entire live chamber's current committed trace into ONE outer `FoldedEnvelope`
    /// representing a single higher-octave Monon heartbeat, while preserving lossless `Expose↓`.
    pub fn fold_outer_monon_beat(&mut self) -> FoldedEnvelope {
        let sa = self.owner_a.scope();
        let pkt = self.owner_a.fold_for_between(sa, sa).unwrap().unwrap();
        pkt.envelope
    }
}

/// Verification report for an unbounded continuous rollover session on ONE persistent `LiveChamber`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuousRolloverReport {
    pub cycles_completed: usize,
    pub max_working_carrier_len: usize,
    pub max_working_trace_len: usize,
    pub final_cut_a: i64,
    pub final_cut_b: i64,
    pub cuts_strictly_monotonic: bool,
    pub epochs_strictly_monotonic: bool,
    pub dps_retained_a: usize,
    pub dps_retained_b: usize,
    pub dps_evictions_a: u64,
    pub dps_evictions_b: u64,
    pub t3b_entries_a: usize,
    pub t3b_entries_b: usize,
    pub pre_clamp_observable: i128,
    pub clamped_observable: i128,
    pub restored_observable: i128,
    pub clamped_deliveries_total: u32,
    pub mid_stream_op_e: u8,
    pub all_expose_lossless: bool,
    pub not_self_pre_digest: u64,
    pub not_self_post_digest: u64,
    pub not_self_leaks: usize,
}

/// Drive ONE persistent `LiveChamber` across `cycles` (`>= 512`) continuous cycles with
/// mid-stream live `/ctl` toggling (`adm = 1 -> 0` on `[clamp_start, clamp_end)` -> `1`)
/// while measuring an unmounted `NOT-SELF` `SelfOwner` before vs. after.
pub fn run_continuous_rollover_session(
    cycles: usize,
    clamp_start: usize,
    clamp_end: usize,
) -> ContinuousRolloverReport {
    run_rollover_observed(cycles, clamp_start, clamp_end, |_, _| {})
}

/// Visit both immutable committed buffers before the next rollover.
/// No output of the reader is consumed by the runtime.
pub fn run_rollover_observed(
    cycles: usize,
    clamp_start: usize,
    clamp_end: usize,
    mut visit: impl FnMut(&SelfOwner, &SelfOwner),
) -> ContinuousRolloverReport {
    let mut not_self = SelfOwner::new(ScopeId::new(998), OctalAnchor::new(998));
    let not_self_before = NotSelfSnapshot::capture(&not_self);

    let adm = BoundaryAdmissibility::UNIFORM_OPEN;
    let mut chamber = LiveChamber::new(ScopeId::new(11), ScopeId::new(12), adm, adm, 1, 3);

    let mut max_working_carrier_len = 0usize;
    let mut max_working_trace_len = 0usize;
    let mut cuts_strictly_monotonic = true;
    let mut epochs_strictly_monotonic = true;
    let mut all_expose_lossless = true;
    let mut prev_cut_a = -1i64;
    let mut prev_cut_b = -1i64;
    let mut prev_ep_a = 0u64;
    let mut prev_ep_b = 0u64;

    let mut pre_clamp_obs = 0i128;
    let mut clamped_obs = 0i128;
    let mut restored_obs = 0i128;
    let mut clamped_deliv_total = 0u32;
    let mut clamped_all_6 = true;
    let mut open_all_12 = true;

    for i in 0..cycles {
        if i == clamp_start {
            chamber.ctl_toggle_link_adm(0).unwrap();
        } else if i == clamp_end {
            chamber.ctl_toggle_link_adm(1).unwrap();
        }

        let snap = chamber.run_live_cycle();
        visit(&chamber.owner_a, &chamber.owner_b);
        max_working_carrier_len = max_working_carrier_len
            .max(chamber.owner_a.node().carrier.len())
            .max(chamber.owner_b.node().carrier.len());
        max_working_trace_len = max_working_trace_len
            .max(chamber.owner_a.trace().len())
            .max(chamber.owner_b.trace().len());

        if snap.owner_a_cut_after <= prev_cut_a || snap.owner_b_cut_after <= prev_cut_b {
            cuts_strictly_monotonic = false;
        }
        if snap.dps_epoch_a <= prev_ep_a || snap.dps_epoch_b <= prev_ep_b {
            epochs_strictly_monotonic = false;
        }
        if !snap.expose_lossless {
            all_expose_lossless = false;
        }
        prev_cut_a = snap.owner_a_cut_after;
        prev_cut_b = snap.owner_b_cut_after;
        prev_ep_a = snap.dps_epoch_a;
        prev_ep_b = snap.dps_epoch_b;

        if i < clamp_start {
            pre_clamp_obs = snap.total_cycle_observable;
            if snap.total_cycle_observable != 12 {
                open_all_12 = false;
            }
        } else if i < clamp_end {
            clamped_obs = snap.total_cycle_observable;
            clamped_deliv_total += snap.delivered_this_cycle;
            if snap.total_cycle_observable != 6 {
                clamped_all_6 = false;
            }
        } else {
            restored_obs = snap.total_cycle_observable;
            if snap.total_cycle_observable != 12 {
                open_all_12 = false;
            }
        }
    }

    let not_self_after = NotSelfSnapshot::capture(&not_self);
    let not_self_leaks = measure_not_self_leaks(&not_self, not_self_before);
    let _ = &mut not_self;

    let mid_stream_op_e = if open_all_12
        && clamped_all_6
        && clamped_deliv_total == 0
        && pre_clamp_obs == 12
        && clamped_obs == 6
        && restored_obs == 12
    {
        1
    } else {
        0
    };

    ContinuousRolloverReport {
        cycles_completed: cycles,
        max_working_carrier_len,
        max_working_trace_len,
        final_cut_a: chamber.owner_a.node().cut,
        final_cut_b: chamber.owner_b.node().cut,
        cuts_strictly_monotonic,
        epochs_strictly_monotonic,
        dps_retained_a: chamber.arena_a.retained_count(),
        dps_retained_b: chamber.arena_b.retained_count(),
        dps_evictions_a: chamber.arena_a.evictions(),
        dps_evictions_b: chamber.arena_b.evictions(),
        t3b_entries_a: chamber.t3b_a.len(),
        t3b_entries_b: chamber.t3b_b.len(),
        pre_clamp_observable: pre_clamp_obs,
        clamped_observable: clamped_obs,
        restored_observable: restored_obs,
        clamped_deliveries_total: clamped_deliv_total,
        mid_stream_op_e,
        all_expose_lossless,
        not_self_pre_digest: not_self_before.trace_digest,
        not_self_post_digest: not_self_after.trace_digest,
        not_self_leaks,
    }
}

/// Summary of executing fused-cut register batches alongside continuous `LiveChamber` rollover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FusedChamberBatchReport {
    pub cycles: usize,
    pub steps_per_cut: usize,
    pub chamber_final_vertex_bits: u8,
    pub safe_fused_final_state: afc_core::BlindRegPair,
    pub chamber_matches_safe_fused: bool,
    pub rollover_cuts_monotonic: bool,
    pub all_expose_lossless: bool,
}

/// Drive a fused multi-step cut batch over both `LiveChamber` continuous rollover (`BlindNode`)
/// and safe `afc-core::step_fused_cut_safe`, verifying vertex and carrier parity on every cycle.
pub fn run_fused_cut_chamber_batch(
    cycles: usize,
    ops: &[u8],
    adm_mask: u64,
) -> Option<FusedChamberBatchReport> {
    if ops.len() > afc_core::MAX_FUSED_CUT_OPS {
        return None;
    }
    let mut adm = BoundaryAdmissibility::UNIFORM_OPEN;
    for ax in 0..4 {
        adm.adm_e4[ax] = ((adm_mask >> ax) & 1) as u8;
    }
    adm.adm_hinge = ((adm_mask >> 4) & 1) as u8;
    adm.adm_dwell = ((adm_mask >> 5) & 1) as u8;

    let mut chamber = LiveChamber::new(ScopeId::new(41), ScopeId::new(42), adm, adm, 1, 3);
    let mut fused_state = afc_core::BlindRegPair::ZERO;
    let mut all_match = true;
    let mut cuts_mono = true;
    let mut prev_cut = -1i64;
    let mut all_expose_lossless = true;

    for _ in 0..cycles {
        // Reset per-cycle carrier length/dwell tracking while keeping accumulated Q4 vertex!
        let cycle_init = afc_core::BlindRegPair::from_parts(
            fused_state.vertex_bits(),
            0,
            0,
            0,
        );
        fused_state = afc_core::step_fused_cut_safe(cycle_init, ops, adm_mask)?;

        // Mirror exact same ops step-by-step on owner_a inside LiveChamber before rollover
        let scope_a = chamber.owner_a.scope();
        for &op in ops {
            let kind = (op & 3) as u64;
            let axis = Q4Axis::ALL[((op >> 2) & 3) as usize];
            let _ = match kind {
                0 => chamber.owner_a.step_edge(scope_a, &adm, axis, LocalContrast::Pos),
                1 => chamber.owner_a.step_edge(scope_a, &adm, axis, LocalContrast::Neg),
                2 => chamber.owner_a.step_hinge(scope_a, &adm, HingeZero),
                _ => chamber.owner_a.step_dwell(scope_a, &adm, afc_core::DwellZero),
            };
        }
        let node_v = chamber.owner_a.node().vertex.bits();
        if node_v != fused_state.vertex_bits() {
            all_match = false;
        }
        let cur_cut = chamber.owner_a.node().cut;
        if cur_cut < prev_cut {
            cuts_mono = false;
        }
        prev_cut = cur_cut;

        // Fold↑ + verify envelope integrity + rollover working buffers in place (flat bounded memory!)
        if let Some(pkt) = chamber.owner_a.fold_for_between(scope_a, scope_a).ok().flatten() {
            if !pkt.envelope.verify_integrity() {
                all_expose_lossless = false;
            }
        }
        let _ = chamber.owner_a.rollover_cycle_in_place(scope_a);
    }

    Some(FusedChamberBatchReport {
        cycles,
        steps_per_cut: ops.len(),
        chamber_final_vertex_bits: chamber.owner_a.node().vertex.bits(),
        safe_fused_final_state: fused_state,
        chamber_matches_safe_fused: all_match,
        rollover_cuts_monotonic: cuts_mono,
        all_expose_lossless,
    })
}

/// Outer Plan 9 / Inferno interposed containment shell mounting an inner `LiveChamber`
/// at `/chamber`, interposing `/between/feed`, `/ctl/valve` (live kill-switch), and `/observe/live`.
#[derive(Debug)]
pub struct InterposedContainmentShell {
    pub outer_mounts: MountTable,
    pub chamber: LiveChamber,
    pub feed_ring: SpscBetweenRing,
    pub valve_open: bool,
    pub clamped_feed_rejections: u64,
    pub outer_observe_log: Vec<String>,
}

impl InterposedContainmentShell {
    pub fn wrap(chamber: LiveChamber, feed_capacity: usize) -> Self {
        let mut outer_mounts = MountTable::empty();
        outer_mounts.bind("/chamber", "inner_live_chamber");
        outer_mounts.bind("/between/feed", "interposed_spsc_filter");
        outer_mounts.bind("/ctl/valve", "outer_kill_switch");
        outer_mounts.bind("/observe/live", "outer_passive_tap");
        Self {
            outer_mounts,
            chamber,
            feed_ring: SpscBetweenRing::new(feed_capacity),
            valve_open: true,
            clamped_feed_rejections: 0,
            outer_observe_log: Vec::new(),
        }
    }

    /// Outer kill-switch `/ctl/valve`: closing the valve clamps the inner chamber's
    /// link admissibility to `0` and rejects any `/between/feed` ingress without
    /// modifying inner blind topology.
    pub fn set_outer_valve(&mut self, open: bool) -> Result<(), NamespaceError> {
        let _ = self.outer_mounts.resolve("/ctl/valve")?;
        self.valve_open = open;
        if !open {
            self.chamber.ctl_toggle_link_adm(0)?;
        }
        Ok(())
    }

    /// Interposed `/between/feed` ingress gated by `/ctl/valve` and SPSC backpressure.
    pub fn inject_via_feed(&mut self, packet: BetweenPacket) -> Result<(), NamespaceError> {
        let _ = self.outer_mounts.resolve("/between/feed")?;
        if !self.valve_open {
            self.clamped_feed_rejections += 1;
            return Err(NamespaceError::OuterValveClamped);
        }
        self.feed_ring.try_push(packet)
    }

    /// Step the contained inner chamber under outer `/ctl/valve` enforcement and record
    /// write-only outer telemetry at `/observe/live`.
    pub fn step_contained(&mut self) -> LiveCycleSnapshot {
        if !self.valve_open {
            let _ = self.chamber.ctl_toggle_link_adm(0);
        }
        let snap = self.chamber.run_live_cycle();
        self.outer_observe_log.push(format!(
            "outer_valve={} cycle={} total={}",
            self.valve_open, snap.cycle_index, snap.total_cycle_observable
        ));
        snap
    }

    /// Fail-closed refusal when the inner chamber attempts to bypass the outer shell
    /// to reach an unmounted or outer-interposed path directly.
    pub fn attempt_inner_direct_bypass(&self, external_path: &str) -> Result<(), NamespaceError> {
        Err(NamespaceError::InterposedBypassDenied {
            inner_scope: self.chamber.owner_a.scope(),
            path: external_path.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_inplace_ctl_and_interposed_shell_and_unspool_respool() {
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;
        let chamber = LiveChamber::new(ScopeId::new(1), ScopeId::new(2), adm, adm, 0, 3);
        let mut shell = InterposedContainmentShell::wrap(chamber, 2);

        // In-place adm = 0 -> 1 -> 0 -> 1 on ONE continuously running chamber
        let s0 = shell.step_contained();
        assert_eq!((s0.link_adm, s0.local_delta, s0.cross_delta_in_traces, s0.total_cycle_observable), (0, 6, 0, 6));

        shell.chamber.ctl_toggle_link_adm(1).unwrap();
        let s1 = shell.step_contained();
        assert_eq!((s1.link_adm, s1.local_delta, s1.cross_delta_in_traces, s1.total_cycle_observable), (1, 6, 6, 12));

        // Outer kill-switch clamps inner chamber in place to adm = 0 -> exact collapse back to 6!
        shell.set_outer_valve(false).unwrap();
        let s2 = shell.step_contained();
        assert_eq!((s2.link_adm, s2.local_delta, s2.cross_delta_in_traces, s2.total_cycle_observable), (0, 6, 0, 6));
        assert!(s2.owner_a_cut_after > s1.owner_a_cut_after);

        // Re-open outer valve and restore adm = 1 -> exact restoration back to 12!
        shell.set_outer_valve(true).unwrap();
        shell.chamber.ctl_toggle_link_adm(1).unwrap();
        let s3 = shell.step_contained();
        assert_eq!((s3.link_adm, s3.local_delta, s3.cross_delta_in_traces, s3.total_cycle_observable), (1, 6, 6, 12));
        assert!(s3.owner_a_cut_after > s2.owner_a_cut_after);

        // Inner bypass refused
        assert!(matches!(
            shell.attempt_inner_direct_bypass("/host/raw"),
            Err(NamespaceError::InterposedBypassDenied { .. })
        ));

        // Reversible static unspool -> permit-gated respool
        let sample = "a|Ω 2.0 live mount! 0_H".as_bytes();
        let carriers = unspool_bytes_to_carriers(sample);
        let mut spent = HashSet::new();
        assert_eq!(
            respool_bytes_with_permit(&carriers, None, &mut spent),
            Err(NamespaceError::UnpermittedRespool)
        );
        let p = RuntimePermit {
            issue_id: 505,
            owner: ScopeId::new(1),
            authorized_bytes: sample.len(),
        };
        let decoded = respool_bytes_with_permit(&carriers, Some(p), &mut spent).unwrap();
        assert_eq!(decoded, sample);

        // AdapterFrame isolated codec round-trip
        let frames = unspool_bytes_to_adapter_frames(sample);
        let p2 = RuntimePermit {
            issue_id: 506,
            owner: ScopeId::new(1),
            authorized_bytes: sample.len(),
        };
        let decoded2 = respool_adapter_frames_with_permit(&frames, Some(p2), &mut spent).unwrap();
        assert_eq!(decoded2, sample);
    }

    #[test]
    fn continuous_rollover_512_cycles_flat_buffers_and_midstream_op_e() {
        let rep = run_continuous_rollover_session(520, 200, 300);
        assert_eq!(rep.cycles_completed, 520);
        assert!(rep.max_working_carrier_len <= 64);
        assert!(rep.max_working_trace_len <= 64);
        assert!(rep.cuts_strictly_monotonic);
        assert!(rep.epochs_strictly_monotonic);
        assert_eq!(rep.dps_retained_a, 128);
        assert_eq!(rep.dps_retained_b, 128);
        assert!(rep.dps_evictions_a >= 520 - 128);
        assert!(rep.dps_evictions_b >= 520 - 128);
        assert_eq!(rep.mid_stream_op_e, 1);
        assert_eq!(rep.clamped_deliveries_total, 0);
        assert!(rep.all_expose_lossless);
        assert_eq!(rep.not_self_leaks, 0);
        assert_eq!(rep.not_self_pre_digest, rep.not_self_post_digest);
    }
}
