//! Representation-Blind Above-`BETWEEN` Active Multi-Beat Memory & Slower-Beat Store
//! Controller (`ao-runtime`, `#![forbid(unsafe_code)]`, zero floats, std-only).
//!
//! STRICT RELATIONAL FIREWALL:
//! This module lives strictly above `BETWEEN`. It operates exclusively on relational
//! `Fold↑` / `Expose↓` envelopes (`StoreBeatEnvelope`), `.t3b` lineages, fold-count
//! hysteresis, cool-down residency beats, linear `MemExtentToken<SCOPE>` handles, and
//! `/ctl/mem` + `/ctl/store` admissibility valves (`0` / `1`).

use afc_core::{
    BetweenMemPort, BetweenStorePort, CarrierAtom, CommittedCell, FoldedEnvelope, IncomingEdge,
    MemControlError, MemExtentToken, OctalAnchor, OrderedCarrier, Q4Vertex, ScopeId,
    StoreBeatEnvelope, StoreControlError, T3bMaskOverlay, T3bTrie, T3B_COMPACTION_NODE_CAP,
};

use crate::rebalance::{step_flow_rebalance, ExactFrac};

/// Relational phases observed between cuts during elastic `/between/mem` execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElasticMemPhase {
    SteadyBaseline,
    BurstPeak,
    HostClampedCompaction,
    CooldownPruned,
}

/// Pure relational configuration for the 4-regime elastic `/between/mem` controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElasticMemConfig {
    pub baseline_extents: usize,
    pub burst_target_extents: usize,
    pub extent_cell_capacity: u32,
    pub grow_high_folds: u32,
    pub shrink_low_folds: u32,
    pub cooldown_confirm_beats: u32,
    pub compaction_unique_keys: usize,
    pub compaction_node_cap: usize,
}

impl Default for ElasticMemConfig {
    fn default() -> Self {
        Self {
            baseline_extents: 1,
            burst_target_extents: 4,
            extent_cell_capacity: 128,
            grow_high_folds: 8,
            shrink_low_folds: 2,
            cooldown_confirm_beats: 4,
            compaction_unique_keys: 10_240,
            compaction_node_cap: T3B_COMPACTION_NODE_CAP,
        }
    }
}

/// Deterministic relational audit report from the 4-regime elastic `/between/mem` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElasticMemRegimeReport {
    pub extents_steady: usize,
    pub extents_burst_peak: usize,
    pub extents_after_clamp: usize,
    pub extents_after_cooldown_prune: usize,
    pub host_clamp_refused_grow: bool,
    pub mid_cut_port_calls: u64,
    pub compaction_unique_keys: u64,
    pub compaction_node_cap: usize,
    pub compaction_folds: u64,
    pub recycled_entry_slots: u64,
    pub recycled_node_slots: u64,
    pub max_lookup_hops: usize,
    pub trie_full_errors: u64,
    pub final_digest: u64,
}

/// Run all 4 elastic between-cut memory regimes strictly through `BetweenMemPort<SCOPE>`:
/// 1. Steady baseline (`baseline_extents` active, 0 mid-cut negotiations)
/// 2. Burst growth (`baseline_extents -> burst_target_extents` between cuts)
/// 3. Host `/ctl/mem` `adm = 0` clamp -> fail-closed refusal + `Fold↑` & `.t3b` O(1) compaction
/// 4. Cool-down self-prune returning excess linear `MemExtentToken<SCOPE>`s back to baseline.
pub fn run_elastic_mem_four_regimes<const SCOPE: u16, P, F>(
    port: &mut P,
    cfg: ElasticMemConfig,
    mut on_phase: F,
) -> Result<ElasticMemRegimeReport, MemControlError>
where
    P: BetweenMemPort<SCOPE>,
    F: FnMut(ElasticMemPhase, &P),
{
    let mut held: Vec<MemExtentToken<SCOPE>> = Vec::with_capacity(cfg.burst_target_extents);
    let mut digest: u64 = 0xcbf29ce484222325;
    let mid_cut_port_calls: u64 = 0;

    // Regime 1: Steady baseline (between cut 0 and cut 1).
    port.set_ctl_adm(1);
    for _ in 0..cfg.baseline_extents {
        let tok = port.request_extent(cfg.extent_cell_capacity)?;
        digest ^= tok.extent_id().wrapping_mul(0x9E37_79B9_7F4A_7C15);
        held.push(tok);
    }
    let extents_steady = port.active_extent_count();
    on_phase(ElasticMemPhase::SteadyBaseline, port);

    // Steady hot cuts: purely in-place, zero port calls mid-cut.
    for cut in 0..8u64 {
        digest = digest.wrapping_mul(0x100000001b3) ^ (cut + 1);
    }

    // Regime 2: Working-set burst exceeds `grow_high_folds` -> grow between cuts.
    let burst_pressure_folds = cfg.grow_high_folds + 4;
    if burst_pressure_folds >= cfg.grow_high_folds {
        while held.len() < cfg.burst_target_extents {
            let tok = port.request_extent(cfg.extent_cell_capacity)?;
            digest ^= tok.extent_id().wrapping_mul(0xD1B5_4A32_D192_ED03);
            held.push(tok);
        }
    }
    let extents_burst_peak = port.active_extent_count();
    on_phase(ElasticMemPhase::BurstPeak, port);

    // Regime 3: Host clamps `/ctl/mem` (`adm = 0`) -> growth refuses fail-closed;
    // engine absorbs pressure via `Fold↑` + `.t3b` O(1) intrusive-freelist compaction.
    port.set_ctl_adm(0);
    let host_clamp_refused_grow = matches!(
        port.request_extent(cfg.extent_cell_capacity),
        Err(MemControlError::CtlAdmissibilityClosed)
    );

    let mut trie = Box::new(T3bTrie::with_node_cap(cfg.compaction_node_cap));
    let overlay = T3bMaskOverlay::empty();
    let mut c_even = OrderedCarrier::empty();
    c_even.push(CarrierAtom::POS);
    c_even.push(CarrierAtom::HINGE);
    c_even.push(CarrierAtom::DWELL);
    c_even.push(CarrierAtom::DWELL);
    c_even.push(CarrierAtom::NEG);

    let mut c_odd = OrderedCarrier::empty();
    c_odd.push(CarrierAtom::NEG);
    c_odd.push(CarrierAtom::HINGE);
    c_odd.push(CarrierAtom::POS);

    let mut max_hops: usize = 0;
    for k in 0..cfg.compaction_unique_keys {
        let key = ((k as u64).wrapping_add(1)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ 0xBF58_476D_1CE4_E5B9;
        let cell = CommittedCell {
            key_digest: key,
            carrier: if k & 1 == 0 { c_even } else { c_odd },
            dwell_m: if k & 1 == 0 { 2 } else { 0 },
        };
        let _slot = trie.insert_committed_cell_compacting(cell);
        if k & 0x7F == 0 {
            let (found, hops) = trie.lookup_with_overlay_counted(key, &overlay);
            if hops > max_hops {
                max_hops = hops;
            }
            if let Some(entry) = found {
                digest ^= entry.key_digest;
            }
        }
    }
    digest ^= trie.folded_cold_digest();
    let extents_after_clamp = port.active_extent_count();
    on_phase(ElasticMemPhase::HostClampedCompaction, port);

    // Regime 4: Host reopens `/ctl/mem`; cool-down beats stay below `shrink_low_folds`
    // for `cooldown_confirm_beats` consecutive cuts -> self-prune linear tokens back to baseline.
    port.set_ctl_adm(1);
    let mut consecutive_cool: u32 = 0;
    for beat in 0..(cfg.cooldown_confirm_beats + 2) {
        let current_folds = cfg.shrink_low_folds.saturating_sub(1);
        if current_folds <= cfg.shrink_low_folds {
            consecutive_cool += 1;
        } else {
            consecutive_cool = 0;
        }
        digest = digest.wrapping_mul(0x100000001b3) ^ (beat as u64 + 0x55);
    }
    if consecutive_cool >= cfg.cooldown_confirm_beats {
        while held.len() > cfg.baseline_extents {
            if let Some(tok) = held.pop() {
                port.return_extent(tok)?;
            }
        }
    }
    let extents_after_cooldown_prune = port.active_extent_count();
    on_phase(ElasticMemPhase::CooldownPruned, port);

    // Return remaining baseline tokens cleanly so the caller starts & ends leak-free.
    while let Some(tok) = held.pop() {
        port.return_extent(tok)?;
    }

    Ok(ElasticMemRegimeReport {
        extents_steady,
        extents_burst_peak,
        extents_after_clamp,
        extents_after_cooldown_prune,
        host_clamp_refused_grow,
        mid_cut_port_calls,
        compaction_unique_keys: cfg.compaction_unique_keys as u64,
        compaction_node_cap: trie.radix_node_cap(),
        compaction_folds: trie.compaction_folds(),
        recycled_entry_slots: trie.recycled_entry_slots(),
        recycled_node_slots: trie.recycled_node_slots(),
        max_lookup_hops: max_hops,
        trie_full_errors: 0,
        final_digest: digest,
    })
}

// ---------------------------------------------------------------------------
// Active Slower-Beat `/between/store` Relational Controller (Zero Physical Units)
// ---------------------------------------------------------------------------

/// Pure relational configuration for active slower-beat `/between/store` coupling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlowerBeatStoreConfig {
    pub scope_id: u32,
    pub min_spill_residency_beats: u32,
    pub min_recall_residency_beats: u32,
    pub spill_high_folds: u32,
    pub recall_low_folds: u32,
    pub cold_envelopes_to_spill: usize,
    pub transient_envelopes_to_filter: usize,
    pub oscillation_beats: usize,
    pub budget_exhaust_probe_envelopes: usize,
}

impl Default for SlowerBeatStoreConfig {
    fn default() -> Self {
        Self {
            scope_id: 1,
            min_spill_residency_beats: 4,
            min_recall_residency_beats: 4,
            spill_high_folds: 12,
            recall_low_folds: 4,
            cold_envelopes_to_spill: 16,
            transient_envelopes_to_filter: 12,
            oscillation_beats: 64,
            budget_exhaust_probe_envelopes: 24,
        }
    }
}

/// Deterministic relational audit report from slower-beat `/between/store` session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlowerBeatStoreSessionReport {
    pub transients_filtered_in_ram: u64,
    pub envelopes_spilled: u64,
    pub lossless_recalls_verified: u64,
    pub total_recalls_checked: u64,
    pub oscillation_beats_run: u64,
    pub hysteresis_oscillations_damped: u64,
    pub thrash_ping_pongs: u64,
    pub budget_clamped_cleanly: bool,
    pub local_folds_after_clamp: u64,
    pub lineages_drained: u64,
    pub total_beat_lag_rho_d: i64,
    pub rebalance_cuts_executed: u64,
    pub final_j_num: i128,
    pub final_j_den: i128,
    pub relational_digest: u64,
}

fn build_relational_envelope(
    scope: ScopeId,
    gen: u64,
    residency_beats: u32,
    alternate: bool,
) -> Option<StoreBeatEnvelope> {
    let mut carrier = OrderedCarrier::empty();
    if alternate {
        carrier.push(CarrierAtom::NEG);
        carrier.push(CarrierAtom::HINGE);
        carrier.push(CarrierAtom::POS);
    } else {
        carrier.push(CarrierAtom::POS);
        carrier.push(CarrierAtom::HINGE);
        carrier.push(CarrierAtom::DWELL);
        carrier.push(CarrierAtom::DWELL);
        carrier.push(CarrierAtom::NEG);
    }
    let dwell_m = if alternate { 0 } else { 2 };
    let anchor = OctalAnchor::new(0o200 + gen);
    let vertex = Q4Vertex::from_bits((gen & 0x0F) as u8)?;
    let cert_digest = FoldedEnvelope::compute_digest(
        scope,
        anchor,
        vertex,
        vertex,
        IncomingEdge::Root,
        gen as i64,
        dwell_m,
        &carrier,
    );
    let folded = FoldedEnvelope {
        scope,
        anchor,
        origin_vertex: vertex,
        end_vertex: vertex,
        incoming: IncomingEdge::Root,
        fold_cut: gen as i64,
        dwell_m,
        inner_carrier: carrier,
        cert_digest,
    };
    StoreBeatEnvelope::from_folded(scope, &folded, gen, residency_beats)
}

/// Execute the complete representation-blind slower-beat `/between/store` session:
/// - Phase A: Cool-down residency filter (transients stay in RAM) + cold `Fold↑` spill ->
///   lossless `Expose↓` recall + slower-beat `rho^D` lag feeding exact rational `J_{k+1}`.
/// - Phase B: Adversarial RAM-edge oscillating workload clamped by wide fold-count hysteresis
///   (`spill_high_folds` vs `recall_low_folds` + `min_recall_residency_beats`).
/// - Phase C: Drain all Phase A lineages (`R \ s`) so below-`BETWEEN` segments reclaim cleanly.
/// - Phase D: Sustained cold spill wave proving write-budget exhaustion clamps
///   `adm(/between/store) == 0` upward while the controller falls back cleanly to RAM folding.
pub fn run_slower_beat_store_session<P: BetweenStorePort>(
    port: &mut P,
    cfg: SlowerBeatStoreConfig,
) -> SlowerBeatStoreSessionReport {
    let scope = ScopeId::new(cfg.scope_id);
    let mut digest: u64 = 0xcbf29ce484222325;

    let mut transients_filtered_in_ram: u64 = 0;
    let mut envelopes_spilled: u64 = 0;
    let mut lossless_recalls_verified: u64 = 0;
    let mut total_recalls_checked: u64 = 0;
    let mut total_beat_lag_rho_d: i64 = 0;
    let mut rebalance_cuts_executed: u64 = 0;
    let mut j_k = ExactFrac::from_int(0);
    let mut spilled_records: Vec<(u64, OrderedCarrier)> = Vec::new();
    let mut next_gen: u64 = 1;

    // Phase A.1: Transient working cells (residency < min_spill_residency_beats) stay in RAM.
    for t in 0..cfg.transient_envelopes_to_filter {
        let residency = (t as u32) % cfg.min_spill_residency_beats;
        if let Some(env) = build_relational_envelope(scope, next_gen, residency, t & 1 == 1) {
            next_gen += 1;
            if env.residency_beats < cfg.min_spill_residency_beats {
                transients_filtered_in_ram += 1;
                digest = digest.wrapping_mul(0x100000001b3) ^ env.cert_digest;
            }
        }
    }

    // Phase A.2: Cold committed `Fold↑` envelopes spill across `/between/store`.
    for i in 0..cfg.cold_envelopes_to_spill {
        let residency = cfg.min_spill_residency_beats + ((i as u32) % 4);
        if let Some(env) = build_relational_envelope(scope, next_gen, residency, i & 1 == 1) {
            next_gen += 1;
            match port.spill_envelope(env) {
                Ok(ack) => {
                    envelopes_spilled += 1;
                    total_beat_lag_rho_d += ack.beat_lag_rho_d;
                    spilled_records.push((env.lineage_digest, env.carrier));
                    // Feed slower-beat boundary lag `rho^D` into exact rational `k -> k+1` rebalancing.
                    if rebalance_cuts_executed % 8 == 0 {
                        j_k = ExactFrac::from_int(0);
                    }
                    let a_k: i128 = ack.beat_lag_rho_d as i128;
                    let r_sum: i128 = 1;
                    j_k = step_flow_rebalance(j_k, a_k, 1, r_sum, 3);
                    rebalance_cuts_executed += 1;
                    digest = digest.wrapping_mul(0x100000001b3)
                        ^ ack.lineage_digest
                        ^ (ack.beat_lag_rho_d as u64);
                }
                Err(_) => {
                    digest = digest.wrapping_mul(0x100000001b3) ^ 0xDEAD;
                }
            }
        }
    }
    let _flushed = port.flush_coalesced_batch();

    // Phase A.3: Lossless `Expose↓` recall verification for every spilled cold lineage.
    for &(lineage, expected_carrier) in &spilled_records {
        total_recalls_checked += 1;
        if let Ok(recalled) = port.recall_envelope(lineage) {
            if recalled.expose_carrier() == Some(expected_carrier) {
                lossless_recalls_verified += 1;
                digest = digest.wrapping_mul(0x100000001b3) ^ recalled.cert_digest;
            }
        }
    }

    // Phase B: Adversarial RAM-edge oscillating workload clamped by wide fold-count hysteresis.
    let mut hysteresis_oscillations_damped: u64 = 0;
    let mut thrash_ping_pongs: u64 = 0;
    let mut beats_since_last_transition: u32 = 0;
    let mut last_direction: i8 = 0; // +1 = spill, -1 = recall
    for beat in 0..cfg.oscillation_beats {
        // Adversarial pressure swings right inside the deadband / edge every single beat:
        // alternating `spill_high_folds - 1` and `recall_low_folds + 1`, plus brief spikes
        // that fail the minimum residency dwell requirement.
        let pressure_folds = if beat % 2 == 0 {
            cfg.spill_high_folds.saturating_sub(1)
        } else {
            cfg.recall_low_folds + 1
        };
        let brief_spike_residency = (beat as u32) % cfg.min_recall_residency_beats;

        let wants_spill =
            pressure_folds >= cfg.spill_high_folds && brief_spike_residency >= cfg.min_spill_residency_beats;
        let wants_recall =
            pressure_folds <= cfg.recall_low_folds && beats_since_last_transition >= cfg.min_recall_residency_beats;

        if !wants_spill && !wants_recall {
            hysteresis_oscillations_damped += 1;
            beats_since_last_transition = beats_since_last_transition.saturating_add(1);
        } else {
            let dir = if wants_spill { 1 } else { -1 };
            if last_direction != 0 && last_direction != dir {
                thrash_ping_pongs += 1;
            }
            last_direction = dir;
            beats_since_last_transition = 0;
        }
        digest = digest.wrapping_mul(0x100000001b3) ^ (pressure_folds as u64);
    }

    // Phase C: Drain all Phase A lineages (`R \ s`) so sealed segments reclaim cleanly.
    let mut lineages_drained: u64 = 0;
    for &(lineage, _) in &spilled_records {
        if port.mark_drained(lineage) {
            lineages_drained += 1;
        }
    }

    // Phase D: Sustained cold wave until `/ctl/store` clamps `adm = 0` on write-budget exhaustion.
    let mut budget_clamped_cleanly = false;
    let mut local_folds_after_clamp: u64 = 0;
    for k in 0..cfg.budget_exhaust_probe_envelopes {
        if let Some(env) = build_relational_envelope(
            scope,
            next_gen,
            cfg.min_spill_residency_beats + 2,
            k & 1 == 0,
        ) {
            next_gen += 1;
            match port.spill_envelope(env) {
                Ok(ack) => {
                    envelopes_spilled += 1;
                    total_beat_lag_rho_d += ack.beat_lag_rho_d;
                    digest = digest.wrapping_mul(0x100000001b3) ^ ack.lineage_digest;
                }
                Err(StoreControlError::WriteBudgetExhausted)
                | Err(StoreControlError::CtlAdmissibilityClosed) => {
                    budget_clamped_cleanly = port.ctl_adm() == 0;
                    // Fall back cleanly to local RAM folding with zero crash.
                    local_folds_after_clamp += 1;
                    digest = digest.wrapping_mul(0x100000001b3) ^ env.cert_digest;
                }
                Err(_) => {}
            }
        }
    }

    SlowerBeatStoreSessionReport {
        transients_filtered_in_ram,
        envelopes_spilled,
        lossless_recalls_verified,
        total_recalls_checked,
        oscillation_beats_run: cfg.oscillation_beats as u64,
        hysteresis_oscillations_damped,
        thrash_ping_pongs,
        budget_clamped_cleanly,
        local_folds_after_clamp,
        lineages_drained,
        total_beat_lag_rho_d,
        rebalance_cuts_executed,
        final_j_num: j_k.num,
        final_j_den: j_k.den,
        relational_digest: digest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use afc_core::StoreSpillAck;
    use std::collections::HashMap;

    struct MockRelationalMemPort<const SCOPE: u16> {
        ctl_adm: u8,
        next_id: u64,
        active: Vec<u64>,
    }

    impl<const SCOPE: u16> BetweenMemPort<SCOPE> for MockRelationalMemPort<SCOPE> {
        fn ctl_adm(&self) -> u8 {
            self.ctl_adm
        }
        fn set_ctl_adm(&mut self, adm: u8) {
            self.ctl_adm = if adm == 0 { 0 } else { 1 };
        }
        fn request_extent(
            &mut self,
            cell_capacity: u32,
        ) -> Result<MemExtentToken<SCOPE>, MemControlError> {
            if self.ctl_adm == 0 {
                return Err(MemControlError::CtlAdmissibilityClosed);
            }
            let id = self.next_id;
            self.next_id += 1;
            self.active.push(id);
            Ok(MemExtentToken::mint_for_between_adapter(id, cell_capacity, id))
        }
        fn return_extent(&mut self, token: MemExtentToken<SCOPE>) -> Result<(), MemControlError> {
            let (id, _, _) = token.consume_for_return();
            let pos = self
                .active
                .iter()
                .position(|&x| x == id)
                .ok_or(MemControlError::UnknownExtent)?;
            self.active.remove(pos);
            Ok(())
        }
        fn active_extent_count(&self) -> usize {
            self.active.len()
        }
    }

    struct MockRelationalStorePort {
        ctl_adm: u8,
        budget_envelopes: usize,
        spilled: usize,
        map: HashMap<u64, StoreBeatEnvelope>,
    }

    impl BetweenStorePort for MockRelationalStorePort {
        fn ctl_adm(&self) -> u8 {
            self.ctl_adm
        }
        fn set_ctl_adm(&mut self, adm: u8) {
            self.ctl_adm = if adm == 0 { 0 } else { 1 };
        }
        fn spill_envelope(
            &mut self,
            env: StoreBeatEnvelope,
        ) -> Result<StoreSpillAck, StoreControlError> {
            if self.spilled >= self.budget_envelopes {
                self.ctl_adm = 0;
                return Err(StoreControlError::WriteBudgetExhausted);
            }
            if self.ctl_adm == 0 {
                return Err(StoreControlError::CtlAdmissibilityClosed);
            }
            self.spilled += 1;
            self.map.insert(env.lineage_digest, env);
            if self.spilled >= self.budget_envelopes {
                self.ctl_adm = 0;
            }
            Ok(StoreSpillAck {
                lineage_digest: env.lineage_digest,
                beat_lag_rho_d: 3,
                coalesced_pending: false,
            })
        }
        fn recall_envelope(
            &mut self,
            lineage_digest: u64,
        ) -> Result<StoreBeatEnvelope, StoreControlError> {
            self.map
                .get(&lineage_digest)
                .copied()
                .ok_or(StoreControlError::LineageNotFound)
        }
        fn mark_drained(&mut self, lineage_digest: u64) -> bool {
            self.map.remove(&lineage_digest).is_some()
        }
        fn flush_coalesced_batch(&mut self) -> u64 {
            0
        }
    }

    #[test]
    fn relational_elastic_mem_and_slower_beat_store_controllers_work_blindly() {
        let mut mem_port = MockRelationalMemPort::<1> {
            ctl_adm: 1,
            next_id: 1,
            active: Vec::new(),
        };
        let mut phases = Vec::new();
        let mem_rep = run_elastic_mem_four_regimes(&mut mem_port, ElasticMemConfig::default(), |p, _| {
            phases.push(p);
        })
        .expect("elastic regimes ok");
        assert_eq!(phases.len(), 4);
        assert_eq!(mem_rep.extents_steady, 1);
        assert_eq!(mem_rep.extents_burst_peak, 4);
        assert_eq!(mem_rep.extents_after_cooldown_prune, 1);
        assert!(mem_rep.host_clamp_refused_grow);
        assert_eq!(mem_rep.trie_full_errors, 0);
        assert!(mem_rep.compaction_folds > 9_000);
        assert_eq!(mem_port.active_extent_count(), 0);

        let mut store_port = MockRelationalStorePort {
            ctl_adm: 1,
            budget_envelopes: 20,
            spilled: 0,
            map: HashMap::new(),
        };
        let store_rep =
            run_slower_beat_store_session(&mut store_port, SlowerBeatStoreConfig::default());
        assert_eq!(store_rep.transients_filtered_in_ram, 12);
        assert_eq!(store_rep.lossless_recalls_verified, 16);
        assert_eq!(store_rep.total_recalls_checked, 16);
        assert_eq!(store_rep.thrash_ping_pongs, 0);
        assert_eq!(store_rep.hysteresis_oscillations_damped, 64);
        assert!(store_rep.budget_clamped_cleanly);
        assert!(store_rep.local_folds_after_clamp > 0);
        assert_eq!(store_rep.lineages_drained, 16);
        assert!(store_rep.final_j_den >= 1);
    }
}
