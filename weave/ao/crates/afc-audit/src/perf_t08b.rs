//! Task 08B (`BND-20261215-08B`) Elastic Hypervisor `/between/mem`, Zero-Malloc Hot-Cut,
//! & Active Slower-Beat SSD `/between/store` Performance Telemetry (`afc-audit`).
//!
//! Strictly `#![forbid(unsafe_code)]`, zero floats (exact integer nanoseconds & KiB).
//! All live wall-clock timings and `VmRSS` snapshots are emitted strictly to `perf-t08b.json`
//! so `acceptance-t08b.json` remains 4-way byte-for-byte identical across stack limits and
//! debug / `--release` builds.

use std::time::Instant;

use ao_runtime::{
    run_elastic_mem_four_regimes, run_slower_beat_store_session, ElasticMemConfig, ElasticMemPhase,
    SlowerBeatStoreConfig,
};
use ao_target_x86_64::{
    read_proc_vm_rss_kib, run_zero_malloc_hot_cut_window, AppendOnlySsdStoreAdapter,
    HypervisorMemAdapter,
};

#[derive(Debug, Clone)]
pub struct T08bMemStorePerfSummary {
    pub allocator_live_verified: bool,
    pub hot_cut_steps: u64,
    pub hot_cut_unique_keys: u64,
    pub hot_cut_t3b_node_cap: usize,
    pub hot_cut_global_allocs: u64,
    pub hot_cut_thread_allocs: u64,
    pub hot_cut_trie_full_errors: u64,
    pub hot_cut_compaction_folds: u64,
    pub hot_cut_max_lookup_hops: usize,
    pub hot_cut_elapsed_ns: u64,
    pub hot_cut_ns_per_step_tenths: u64,
    pub elastic_regimes_elapsed_ns: u64,
    pub vm_rss_before_kib: u64,
    pub vm_rss_steady_kib: u64,
    pub vm_rss_burst_peak_kib: u64,
    pub vm_rss_after_prune_kib: u64,
    pub maps_steady_verified: usize,
    pub maps_burst_peak_verified: usize,
    pub maps_after_prune_verified: usize,
    pub maps_returned_still_mapped: usize,
    pub maps_rise_and_return_ok: bool,
    pub store_session_elapsed_ns: u64,
    pub store_physical_blocks_written: u64,
    pub store_in_place_overwrites: u64,
    pub store_sub_block_trickles: u64,
    pub store_segments_discarded: u64,
    pub store_discard_syscall_supported: bool,
    pub store_hysteresis_damped: u64,
    pub store_thrash_ping_pongs: u64,
    pub store_budget_clamped_cleanly: bool,
    pub store_v04_digest_on_eq_off: bool,
}

impl T08bMemStorePerfSummary {
    pub fn to_json_fragment(&self) -> String {
        format!(
            "  \"t08b_elastic_mem_and_store\": {{\n\
             \x20   \"allocator_live_verified\": {},\n\
             \x20   \"hot_cut_steps\": {},\n\
             \x20   \"hot_cut_unique_keys\": {},\n\
             \x20   \"hot_cut_t3b_node_cap\": {},\n\
             \x20   \"hot_cut_global_allocs\": {},\n\
             \x20   \"hot_cut_thread_allocs\": {},\n\
             \x20   \"hot_cut_trie_full_errors\": {},\n\
             \x20   \"hot_cut_compaction_folds\": {},\n\
             \x20   \"hot_cut_max_lookup_hops\": {},\n\
             \x20   \"hot_cut_elapsed_ns\": {},\n\
             \x20   \"hot_cut_ns_per_step_tenths\": {},\n\
             \x20   \"elastic_regimes_elapsed_ns\": {},\n\
             \x20   \"vm_rss_before_kib\": {},\n\
             \x20   \"vm_rss_steady_kib\": {},\n\
             \x20   \"vm_rss_burst_peak_kib\": {},\n\
             \x20   \"vm_rss_after_prune_kib\": {},\n\
             \x20   \"maps_steady_verified\": {},\n\
             \x20   \"maps_burst_peak_verified\": {},\n\
             \x20   \"maps_after_prune_verified\": {},\n\
             \x20   \"maps_returned_still_mapped\": {},\n\
             \x20   \"maps_rise_and_return_ok\": {},\n\
             \x20   \"store_session_elapsed_ns\": {},\n\
             \x20   \"store_physical_blocks_written\": {},\n\
             \x20   \"store_in_place_overwrites\": {},\n\
             \x20   \"store_sub_block_trickles\": {},\n\
             \x20   \"store_segments_discarded\": {},\n\
             \x20   \"store_discard_syscall_supported\": {},\n\
             \x20   \"store_hysteresis_damped\": {},\n\
             \x20   \"store_thrash_ping_pongs\": {},\n\
             \x20   \"store_budget_clamped_cleanly\": {},\n\
             \x20   \"store_v04_digest_on_eq_off\": {}\n\
             \x20 }}",
            self.allocator_live_verified,
            self.hot_cut_steps,
            self.hot_cut_unique_keys,
            self.hot_cut_t3b_node_cap,
            self.hot_cut_global_allocs,
            self.hot_cut_thread_allocs,
            self.hot_cut_trie_full_errors,
            self.hot_cut_compaction_folds,
            self.hot_cut_max_lookup_hops,
            self.hot_cut_elapsed_ns,
            self.hot_cut_ns_per_step_tenths,
            self.elastic_regimes_elapsed_ns,
            self.vm_rss_before_kib,
            self.vm_rss_steady_kib,
            self.vm_rss_burst_peak_kib,
            self.vm_rss_after_prune_kib,
            self.maps_steady_verified,
            self.maps_burst_peak_verified,
            self.maps_after_prune_verified,
            self.maps_returned_still_mapped,
            self.maps_rise_and_return_ok,
            self.store_session_elapsed_ns,
            self.store_physical_blocks_written,
            self.store_in_place_overwrites,
            self.store_sub_block_trickles,
            self.store_segments_discarded,
            self.store_discard_syscall_supported,
            self.store_hysteresis_damped,
            self.store_thrash_ping_pongs,
            self.store_budget_clamped_cleanly,
            self.store_v04_digest_on_eq_off,
        )
    }
}

/// Measure live Task 08B elastic `/between/mem` (`1 -> 4 -> 1` in `/proc/self/maps` + `VmRSS`),
/// `100,000`-step zero-malloc hot-cut window, and slower-beat SSD `/between/store` session.
pub fn run_t08b_mem_store_perf() -> T08bMemStorePerfSummary {
    let vm_rss_before_kib = read_proc_vm_rss_kib().unwrap_or(0);
    let mut vm_rss_steady_kib = 0u64;
    let mut vm_rss_burst_peak_kib = 0u64;
    let mut vm_rss_after_prune_kib = 0u64;
    let mut maps_steady_verified = 0usize;
    let mut maps_burst_peak_verified = 0usize;
    let mut maps_after_prune_verified = 0usize;
    let mut maps_returned_still_mapped = 0usize;

    let mut adapter = HypervisorMemAdapter::<1>::new(4);
    let t_el = Instant::now();
    let _el_rep = run_elastic_mem_four_regimes(
        &mut adapter,
        ElasticMemConfig::default(),
        |phase, ad| {
            let snap = ad.snapshot_telemetry();
            match phase {
                ElasticMemPhase::SteadyBaseline => {
                    vm_rss_steady_kib = snap.vm_rss_kib;
                    maps_steady_verified = snap.active_verified_in_proc_maps;
                }
                ElasticMemPhase::BurstPeak => {
                    vm_rss_burst_peak_kib = snap.vm_rss_kib;
                    maps_burst_peak_verified = snap.active_verified_in_proc_maps;
                }
                ElasticMemPhase::HostClampedCompaction => {}
                ElasticMemPhase::CooldownPruned => {
                    vm_rss_after_prune_kib = snap.vm_rss_kib;
                    maps_after_prune_verified = snap.active_verified_in_proc_maps;
                    maps_returned_still_mapped = snap.returned_still_mapped_count;
                }
            }
        },
    )
    .expect("elastic_mem 4-regime perf run must succeed");
    let elastic_regimes_elapsed_ns = t_el.elapsed().as_nanos() as u64;
    drop(adapter);

    let hot = run_zero_malloc_hot_cut_window(100_000, 10_240);
    let hot_cut_ns_per_step_tenths =
        (hot.elapsed_ns.saturating_mul(10)) / hot.steps_executed.max(1);

    let cfg = SlowerBeatStoreConfig::default();
    let t_st = Instant::now();
    let mut store_on = AppendOnlySsdStoreAdapter::new(5, true).expect("open store on");
    let rep_on = run_slower_beat_store_session(&mut store_on, cfg);
    let audit_on = store_on.physical_audit();
    let store_session_elapsed_ns = t_st.elapsed().as_nanos() as u64;

    let mut store_off = AppendOnlySsdStoreAdapter::new(5, false).expect("open store off");
    let rep_off = run_slower_beat_store_session(&mut store_off, cfg);

    let maps_rise_and_return_ok = maps_steady_verified == 1
        && maps_burst_peak_verified == 4
        && maps_after_prune_verified == 1
        && maps_returned_still_mapped == 0;

    T08bMemStorePerfSummary {
        allocator_live_verified: hot.allocator_live_verified,
        hot_cut_steps: hot.steps_executed,
        hot_cut_unique_keys: hot.unique_keys_inserted,
        hot_cut_t3b_node_cap: hot.t3b_node_cap,
        hot_cut_global_allocs: hot.heap_allocs_during_window,
        hot_cut_thread_allocs: hot.thread_heap_allocs_during_window,
        hot_cut_trie_full_errors: hot.trie_full_errors,
        hot_cut_compaction_folds: hot.compaction_folds,
        hot_cut_max_lookup_hops: hot.max_lookup_hops,
        hot_cut_elapsed_ns: hot.elapsed_ns,
        hot_cut_ns_per_step_tenths,
        elastic_regimes_elapsed_ns,
        vm_rss_before_kib,
        vm_rss_steady_kib,
        vm_rss_burst_peak_kib,
        vm_rss_after_prune_kib,
        maps_steady_verified,
        maps_burst_peak_verified,
        maps_after_prune_verified,
        maps_returned_still_mapped,
        maps_rise_and_return_ok,
        store_session_elapsed_ns,
        store_physical_blocks_written: audit_on.physical_blocks_written,
        store_in_place_overwrites: audit_on.in_place_overwrites,
        store_sub_block_trickles: audit_on.sub_block_trickle_flushes,
        store_segments_discarded: audit_on.segments_discarded,
        store_discard_syscall_supported: audit_on.discard_syscall_supported,
        store_hysteresis_damped: rep_on.hysteresis_oscillations_damped,
        store_thrash_ping_pongs: rep_on.thrash_ping_pongs,
        store_budget_clamped_cleanly: rep_on.budget_clamped_cleanly && audit_on.ctl_adm_final == 0,
        store_v04_digest_on_eq_off: rep_on.relational_digest == rep_off.relational_digest,
    }
}
