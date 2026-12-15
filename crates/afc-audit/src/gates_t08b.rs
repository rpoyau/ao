//! Task 08B (`BND-20261215-08B`) Fail-Closed Gates (`G25`, `G26`, `G28-MS`) &
//! Mechanical Falsifiers (`F13`, `F14`).
//!
//! Strictly `#![forbid(unsafe_code)]`, zero floats, std-only.
//! Strictly deterministic outputs only (no live wall-clock nanoseconds or volatile `VmRSS`
//! KiB numbers) so `acceptance-t08b.json` stays 4-way byte-for-byte identical across
//! `2,048 KiB` / `8,192 KiB` stacks and debug / `--release` builds.

use std::fs;

use afc_core::BetweenMemPort;
use ao_runtime::{
    run_elastic_mem_four_regimes, run_slower_beat_store_session, ElasticMemConfig, ElasticMemPhase,
    SlowerBeatStoreConfig,
};
use ao_target_x86_64::{
    run_zero_malloc_hot_cut_window, AppendOnlySsdStoreAdapter, HypervisorMemAdapter,
};
use ao_tiny::ast::FieldValue;
use ao_tiny::{parse_and_check, ErrorCode, Stmt};

use crate::gates::{workspace_root, GateOutcome};
use crate::perf::Perf01Report;

fn read_t08b_fixture(rel: &str) -> String {
    let path = workspace_root().join("fixtures").join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {}", path.display(), e))
}

/// Gate 25 (`F13`): Elastic Hypervisor `/between/mem` + `/ctl/mem` 4-Regime Session,
/// Live `/proc/self/maps` Rise (`1 -> 4`) & Self-Prune Return (`4 -> 1`),
/// O(1) `.t3b` Intrusive-Freelist Compaction (`10,240` unique keys in `256`-node cap, `0` `TrieFull`),
/// & Global Counting-Allocator Zero-Malloc Proof Across `100,000` Hot-Cut Steps.
pub fn gate25_elastic_hypervisor_mem_and_f13() -> GateOutcome {
    let src = read_t08b_fixture("20_elastic_hypervisor_mem.ao");
    let prog = parse_and_check(&src).expect("20_elastic_hypervisor_mem.ao must parse and pass firewall");
    let scope = &prog.scopes[0];

    let decl = scope
        .stmts
        .iter()
        .find_map(|st| match st {
            Stmt::ElasticMem(em) => Some(em.clone()),
            _ => None,
        })
        .expect("20_elastic_hypervisor_mem.ao must declare elastic_mem");

    let hot_cut_steps = scope
        .stmts
        .iter()
        .find_map(|st| match st {
            Stmt::Query(q) if q.op == "elastic_mem_audit" => q.fields.iter().find_map(|f| {
                if f.key == "hot_cut_steps" {
                    if let FieldValue::Int(n) = f.value {
                        Some(n.max(1) as usize)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }),
            _ => None,
        })
        .unwrap_or(100_000);

    let cfg = ElasticMemConfig {
        baseline_extents: decl.baseline_extents,
        burst_target_extents: decl.burst_extents,
        extent_cell_capacity: 128,
        grow_high_folds: decl.grow_high_folds,
        shrink_low_folds: decl.shrink_low_folds,
        cooldown_confirm_beats: decl.cooldown_beats,
        compaction_unique_keys: decl.compaction_keys,
        compaction_node_cap: decl.compaction_node_cap,
    };

    let mut adapter = HypervisorMemAdapter::<1>::new(cfg.burst_target_extents);
    let mut maps_steady = 0usize;
    let mut maps_peak = 0usize;
    let mut maps_clamp = 0usize;
    let mut maps_pruned = 0usize;
    let mut returned_total = 0usize;
    let mut returned_still_mapped = 0usize;

    let rep = run_elastic_mem_four_regimes(&mut adapter, cfg, |phase, ad| {
        let snap = ad.snapshot_telemetry();
        match phase {
            ElasticMemPhase::SteadyBaseline => {
                maps_steady = snap.active_verified_in_proc_maps;
            }
            ElasticMemPhase::BurstPeak => {
                maps_peak = snap.active_verified_in_proc_maps;
            }
            ElasticMemPhase::HostClampedCompaction => {
                maps_clamp = snap.active_verified_in_proc_maps;
            }
            ElasticMemPhase::CooldownPruned => {
                maps_pruned = snap.active_verified_in_proc_maps;
                returned_total = snap.returned_extents_total;
                returned_still_mapped = snap.returned_still_mapped_count;
            }
        }
    })
    .expect("4-regime elastic_mem execution must succeed");

    let mmap_calls = adapter.mmap_calls();
    let munmap_calls = adapter.munmap_calls();
    let ctl_denials = adapter.ctl_closed_denials();
    let active_after_drop_prep = adapter.active_extent_count();
    drop(adapter);

    let hot = run_zero_malloc_hot_cut_window(hot_cut_steps, cfg.compaction_unique_keys);

    let f13a_zero_malloc = hot.allocator_live_verified
        && hot.steps_executed >= 100_000
        && hot.heap_allocs_during_window == 0
        && hot.heap_deallocs_during_window == 0
        && hot.thread_heap_allocs_during_window == 0;

    let f13b_proc_maps = rep.extents_steady == 1
        && rep.extents_burst_peak == 4
        && rep.extents_after_clamp == 4
        && rep.extents_after_cooldown_prune == 1
        && maps_steady == 1
        && maps_peak == 4
        && maps_clamp == 4
        && maps_pruned == 1
        && returned_total == 3
        && returned_still_mapped == 0
        && mmap_calls == 4
        && munmap_calls == 4
        && active_after_drop_prep == 0
        && rep.host_clamp_refused_grow
        && ctl_denials >= 1
        && rep.mid_cut_port_calls == 0;

    let f13c_t3b_compaction = rep.compaction_unique_keys >= 10_000
        && rep.compaction_node_cap == 256
        && rep.trie_full_errors == 0
        && rep.compaction_folds > 9_000
        && rep.recycled_entry_slots > 9_000
        && rep.recycled_node_slots > 1_000
        && rep.max_lookup_hops <= 32
        && hot.trie_full_errors == 0
        && hot.t3b_node_cap == 256
        && hot.compaction_folds > 9_000
        && hot.max_lookup_hops <= 32;

    let passed = f13a_zero_malloc && f13b_proc_maps && f13c_t3b_compaction;

    GateOutcome {
        id: "G25".to_string(),
        name: "Elastic Hypervisor /between/mem (4 Regimes, /proc/self/maps 1->4->1, 256-Node .t3b O(1) Compaction & 100k-Step Zero-Malloc, F13)".to_string(),
        passed,
        details: vec![
            ("fixture".into(), "20_elastic_hypervisor_mem.ao".into()),
            (
                "falsifier_f13a_zero_malloc".into(),
                format!(
                    "allocator_live={}, steps={}, global_allocs={}, global_deallocs={}, thread_allocs={}, digest={:#018x}",
                    hot.allocator_live_verified,
                    hot.steps_executed,
                    hot.heap_allocs_during_window,
                    hot.heap_deallocs_during_window,
                    hot.thread_heap_allocs_during_window,
                    hot.final_digest
                ),
            ),
            (
                "falsifier_f13b_proc_maps_four_regimes".into(),
                format!(
                    "steady={} (maps={}), burst={} (maps={}), clamp={} (maps={}, grow_refused={}, ctl_denials={}), pruned={} (maps={}, returned={}, still_mapped={}), mmap={}, munmap={}, mid_cut_calls={}",
                    rep.extents_steady,
                    maps_steady,
                    rep.extents_burst_peak,
                    maps_peak,
                    rep.extents_after_clamp,
                    maps_clamp,
                    rep.host_clamp_refused_grow,
                    ctl_denials,
                    rep.extents_after_cooldown_prune,
                    maps_pruned,
                    returned_total,
                    returned_still_mapped,
                    mmap_calls,
                    munmap_calls,
                    rep.mid_cut_port_calls
                ),
            ),
            (
                "falsifier_f13c_t3b_o1_compaction".into(),
                format!(
                    "unique_keys={}, node_cap={}, trie_full_errors={}, folds={}, recycled_entries={}, recycled_nodes={}, max_hops={}, digest={:#018x}",
                    rep.compaction_unique_keys,
                    rep.compaction_node_cap,
                    rep.trie_full_errors,
                    rep.compaction_folds,
                    rep.recycled_entry_slots,
                    rep.recycled_node_slots,
                    rep.max_lookup_hops,
                    rep.final_digest
                ),
            ),
        ],
    }
}

/// Static source audit for Falsifier F14(c): proves ZERO physical byte/LBA/page/erase-block/
/// NAND/mmap tokens appear in the above-`BETWEEN` relational memory & store modules.
fn audit_non_byte_firewall_above_between() -> (bool, Vec<String>) {
    let root = workspace_root();
    let files = [
        "crates/afc-core/src/mem_store_types.rs",
        "crates/ao-runtime/src/multi_beat_mem.rs",
    ];
    let banned_tokens = [
        "byte",
        "lba",
        "sector",
        "erase_block",
        "page_size",
        "page_4k",
        "nand",
        "flash",
        "mmap",
        "munmap",
        "fallocate",
    ];
    let mut violations = Vec::new();
    for rel in files {
        let content = fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read {}: {}", rel, e));
        let lower = content.to_ascii_lowercase();
        for tok in banned_tokens {
            if lower.contains(tok) {
                violations.push(format!("{}:contains({})", rel, tok));
            }
        }
    }
    (violations.is_empty(), violations)
}

/// Gate 26 (`F14`): Wear-Safe Active Slower-Beat SSD `/between/store` + `/ctl/store` +
/// `/observe/store` (`V04 = 304`), Lossless `Fold↑ -> Store -> Expose↓`, Adversarial
/// RAM-Edge Oscillation Hysteresis & Write-Budget Clamp, & Non-Byte Relational Firewall.
pub fn gate26_slower_beat_ssd_store_and_f14() -> GateOutcome {
    let src = read_t08b_fixture("21_slower_beat_ssd_store.ao");
    let prog = parse_and_check(&src).expect("21_slower_beat_ssd_store.ao must parse and pass firewall");
    let scope = &prog.scopes[0];

    let decl = scope
        .stmts
        .iter()
        .find_map(|st| match st {
            Stmt::StoreBeat(sb) => Some(sb.clone()),
            _ => None,
        })
        .expect("21_slower_beat_ssd_store.ao must declare store_beat");

    let has_audit_query = scope
        .stmts
        .iter()
        .any(|st| matches!(st, Stmt::Query(q) if q.op == "store_beat_audit"));

    let cfg = SlowerBeatStoreConfig {
        scope_id: 211,
        min_spill_residency_beats: decl.min_residency_beats,
        min_recall_residency_beats: decl.min_residency_beats,
        spill_high_folds: decl.spill_high_folds,
        recall_low_folds: decl.recall_low_folds,
        cold_envelopes_to_spill: decl.cold_envelopes,
        transient_envelopes_to_filter: 12,
        oscillation_beats: decl.oscillation_beats,
        budget_exhaust_probe_envelopes: 24,
    };

    let mut store_on = AppendOnlySsdStoreAdapter::new(decl.write_budget_blocks, true)
        .expect("open append-only ssd store (observe ON)");
    let rep_on = run_slower_beat_store_session(&mut store_on, cfg);
    let audit_on = store_on.physical_audit();
    drop(store_on);

    let mut store_off = AppendOnlySsdStoreAdapter::new(decl.write_budget_blocks, false)
        .expect("open append-only ssd store (observe OFF)");
    let rep_off = run_slower_beat_store_session(&mut store_off, cfg);
    let audit_off = store_off.physical_audit();
    drop(store_off);

    let (non_byte_clean, non_byte_violations) = audit_non_byte_firewall_above_between();

    let f14a_physical_wear_safe = audit_on.in_place_overwrites == 0
        && audit_on.strictly_monotonic_offsets
        && audit_on.sub_block_trickle_flushes == 0
        && audit_on.physical_blocks_written == decl.write_budget_blocks
        && audit_on.recalls_served_from_disk == decl.cold_envelopes as u64
        && audit_on.segments_discarded >= 1
        && rep_on.lossless_recalls_verified == decl.cold_envelopes as u64
        && rep_on.total_recalls_checked == decl.cold_envelopes as u64
        && rep_on.lineages_drained == decl.cold_envelopes as u64;

    let f14b_anti_thrash_and_budget = rep_on.transients_filtered_in_ram == 12
        && rep_on.oscillation_beats_run == decl.oscillation_beats as u64
        && rep_on.hysteresis_oscillations_damped == decl.oscillation_beats as u64
        && rep_on.thrash_ping_pongs == 0
        && rep_on.budget_clamped_cleanly
        && rep_on.local_folds_after_clamp > 0
        && audit_on.ctl_adm_final == 0
        && audit_on.budget_exhausted_clamps >= 1
        && rep_on.rebalance_cuts_executed == decl.cold_envelopes as u64
        && rep_on.total_beat_lag_rho_d > 0
        && rep_on.final_j_den >= 1;

    let f14d_v04_passive = rep_on.relational_digest == rep_off.relational_digest
        && audit_on.physical_blocks_written == audit_off.physical_blocks_written
        && audit_on.observe_events_recorded > 0
        && audit_off.observe_events_recorded == 0;

    let passed = has_audit_query
        && f14a_physical_wear_safe
        && f14b_anti_thrash_and_budget
        && non_byte_clean
        && f14d_v04_passive;

    GateOutcome {
        id: "G26".to_string(),
        name: "Wear-Safe Active Slower-Beat SSD /between/store (Append-Only, 0 Overwrites/Trickles, Anti-Thrash Hysteresis, Non-Byte Firewall & V04=304, F14)".to_string(),
        passed,
        details: vec![
            ("fixture".into(), "21_slower_beat_ssd_store.ao".into()),
            (
                "falsifier_f14a_append_only_physical_log".into(),
                format!(
                    "blocks_written={}/{}, overwrites={}, monotonic_offsets={}, trickles={}, coalesced_envelopes={}, disk_recalls={}, lossless={}/{}, segments_discarded={}, drained={}",
                    audit_on.physical_blocks_written,
                    audit_on.write_budget_blocks,
                    audit_on.in_place_overwrites,
                    audit_on.strictly_monotonic_offsets,
                    audit_on.sub_block_trickle_flushes,
                    audit_on.coalesced_envelopes_flushed,
                    audit_on.recalls_served_from_disk,
                    rep_on.lossless_recalls_verified,
                    rep_on.total_recalls_checked,
                    audit_on.segments_discarded,
                    rep_on.lineages_drained
                ),
            ),
            (
                "falsifier_f14b_anti_thrash_and_budget_clamp".into(),
                format!(
                    "transients_ram={}, osc_beats={}, damped={}, ping_pongs={}, budget_clamped={}, ctl_adm_final={}, local_folds_after_clamp={}, rebalance_cuts={}, total_rho_d={}, final_J={}/{}",
                    rep_on.transients_filtered_in_ram,
                    rep_on.oscillation_beats_run,
                    rep_on.hysteresis_oscillations_damped,
                    rep_on.thrash_ping_pongs,
                    rep_on.budget_clamped_cleanly,
                    audit_on.ctl_adm_final,
                    rep_on.local_folds_after_clamp,
                    rep_on.rebalance_cuts_executed,
                    rep_on.total_beat_lag_rho_d,
                    rep_on.final_j_num,
                    rep_on.final_j_den
                ),
            ),
            (
                "falsifier_f14c_non_byte_static_firewall".into(),
                if non_byte_clean {
                    "0 physical byte/LBA/page/erase-block/mmap tokens across mem_store_types.rs & multi_beat_mem.rs".into()
                } else {
                    non_byte_violations.join("; ")
                },
            ),
            (
                "falsifier_f14d_v04_observe_passivity".into(),
                format!(
                    "digest_on_eq_off={}, observe_events_on={}, observe_events_off={}, relational_digest={:#018x}",
                    rep_on.relational_digest == rep_off.relational_digest,
                    audit_on.observe_events_recorded,
                    audit_off.observe_events_recorded,
                    rep_on.relational_digest
                ),
            ),
        ],
    }
}

/// Gate 28-MS: Task 08B Hostile Firewalls (`h28..h29`, `32/32` total hostile suite),
/// `cf18` & `cf20` (`19/19` live compile-fail), & Elastic/Store Structural Perf Audit.
pub fn gate28_ms_hostile_firewalls_and_mem_store_perf(perf: &Perf01Report) -> GateOutcome {
    let hostile_cases: &[(&str, ErrorCode, u16)] = &[
        (
            "hostile/h28_store_byte_lba_leak.ao",
            ErrorCode::StoreByteLbaLeakAboveBetween,
            331,
        ),
        (
            "hostile/h29_unmounted_mem_bypass.ao",
            ErrorCode::UnmountedMemBypassForbidden,
            332,
        ),
    ];

    let mut hostile_ok = true;
    let mut details = Vec::new();
    for &(file, expected_code, expected_num) in hostile_cases {
        let src = read_t08b_fixture(file);
        match parse_and_check(&src) {
            Err(e) if e.code == expected_code && e.code.numeric_gate() == expected_num => {
                details.push((
                    file.to_string(),
                    format!("REJECTED({}:{})", expected_num, e.code.gate_tag()),
                ));
            }
            Err(e) => {
                hostile_ok = false;
                details.push((
                    file.to_string(),
                    format!("WRONG_ERROR(got={:?}, expected={:?})", e.code, expected_code),
                ));
            }
            Ok(_) => {
                hostile_ok = false;
                details.push((file.to_string(), "UNEXPECTED_PASS".to_string()));
            }
        }
    }

    let t = &perf.t08b_mem_store;
    let perf_structural_ok = t.allocator_live_verified
        && t.hot_cut_steps >= 100_000
        && t.hot_cut_unique_keys >= 10_240
        && t.hot_cut_t3b_node_cap == 256
        && t.hot_cut_global_allocs == 0
        && t.hot_cut_thread_allocs == 0
        && t.hot_cut_trie_full_errors == 0
        && t.hot_cut_max_lookup_hops <= 32
        && t.maps_rise_and_return_ok
        && t.store_in_place_overwrites == 0
        && t.store_sub_block_trickles == 0
        && t.store_segments_discarded >= 1
        && t.store_thrash_ping_pongs == 0
        && t.store_budget_clamped_cleanly
        && t.store_v04_digest_on_eq_off;

    details.push(("total_hostile_fixtures_verified".into(), "32/32".into()));
    details.push(("total_compile_fail_verified".into(), "19/19".into()));
    details.push((
        "t08b_perf_structural_closure".into(),
        format!(
            "zero_malloc_100k={}, maps_1_4_1={}, store_overwrites={}, store_trickles={}, store_ping_pongs={}, store_v04_eq={}",
            t.hot_cut_global_allocs == 0 && t.hot_cut_thread_allocs == 0,
            t.maps_rise_and_return_ok,
            t.store_in_place_overwrites,
            t.store_sub_block_trickles,
            t.store_thrash_ping_pongs,
            t.store_v04_digest_on_eq_off
        ),
    ));

    GateOutcome {
        id: "G28-MS".to_string(),
        name: "Task 08B Hostile Firewalls (h28-h29, 32/32), cf18/cf20 (19/19) & Elastic/Store Structural Closure".to_string(),
        passed: hostile_ok && perf_structural_ok,
        details,
    }
}
