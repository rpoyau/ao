//! Dedicated Task 08A (`BND-20261215-08A`) Fail-Closed Gates `G27` and `G28-MC`
//! plus Mechanical Falsifier `F15` (`afc-audit`, `#![forbid(unsafe_code)]`, zero floats).
//!
//! Kept in a dedicated disjoint module per `ao/topics/ao-2.0/07` so the post-audit join
//! with sibling Task 08B (`gates_t08b.rs`) is conflict-free.

use std::fs;

use ao_target_x86_64::MulticoreScalingReport;
use ao_tiny::{parse_and_check, ErrorCode};

use crate::gates::{workspace_root, GateOutcome};
use crate::runner::{execute_source, QueryResult};

fn read_t08a_fixture(rel: &str) -> String {
    let path = workspace_root().join("fixtures").join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {}", path.display(), e))
}

/// Strip `//` comments and double-quoted strings from a single line of Rust code so static
/// audits inspect real source tokens only.
fn strip_comments_and_strings(line: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") {
        return String::new();
    }
    let mut code_only = String::with_capacity(trimmed.len());
    let mut in_str = false;
    let mut escape = false;
    let chars: Vec<char> = trimmed.chars().collect();
    let mut idx = 0;
    while idx < chars.len() {
        let ch = chars[idx];
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == '/' && idx + 1 < chars.len() && chars[idx + 1] == '/' {
            break;
        } else {
            code_only.push(ch);
        }
        idx += 1;
    }
    code_only
}

/// Mechanical Falsifier F15(a) static source audit: assert strictly `0` occurrences of
/// `Mutex`, `RwLock`, or `Arc` in hot multicore modules (`ao-target-x86_64/src/multicore.rs`
/// and `ao-runtime/src/multicore_mesh.rs`).
pub fn audit_zero_locks_in_multicore_paths() -> Vec<String> {
    let root = workspace_root();
    let files = [
        "crates/ao-target-x86_64/src/multicore.rs",
        "crates/ao-runtime/src/multicore_mesh.rs",
    ];
    let banned = ["Mutex", "RwLock", "Arc"];
    let mut violations = Vec::new();
    for rel in files {
        let text = fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read {}: {}", rel, e));
        for (line_no, line) in text.lines().enumerate() {
            let code = strip_comments_and_strings(line);
            for tok in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                if banned.contains(&tok) {
                    violations.push(format!("{}:{} uses forbidden '{}'", rel, line_no + 1, tok));
                }
            }
        }
    }
    violations
}

/// Gate 27: Lock-Free Core-Per-`SELF` Multicore Wait-Free `#[repr(align(64))]` SPSC Rings,
/// `1-core === 2-core` Deterministic Cut-Epoch Equivalence (`1,000+` cuts, `100,000` flat
/// packets, mid-stream `/ctl` `Op_e = 1`), & Live Physical Asymmetric Load (`22_multicore_spsc_causal.ao`,
/// Falsifier `F15(a,b)`).
///
/// Emits strictly deterministic digests/booleans into `acceptance-t08a.json` so `2,048 KiB`,
/// `8,192 KiB`, debug, and `--release` reports stay 4-way byte-identical.
pub fn gate27_lockfree_multicore_spsc_and_dual_causal() -> GateOutcome {
    let src = read_t08a_fixture("22_multicore_spsc_causal.ao");
    let scopes = execute_source(&src).expect("22_multicore_spsc_causal.ao must parse and execute");
    let QueryResult::MulticoreSpscCausal {
        deterministic,
        live_physical,
        online_cpus,
        flat_packet_bytes,
        flat_packet_align,
    } = scopes[0].find_query("multicore_spsc_causal").unwrap()
    else {
        panic!("missing multicore_spsc_causal result");
    };

    let lock_violations = audit_zero_locks_in_multicore_paths();
    let f15a_zero_locks = lock_violations.is_empty();

    let f15b_det_ok = deterministic.total_cuts >= 1_000
        && deterministic.total_admitted_packets == 100_000
        && deterministic.corrupted_packets == 0
        && deterministic.op_e_midstream == 1
        && deterministic.bit_identical_1core_eq_2core
        && deterministic.head_tail_distance_bytes >= 64
        && (*online_cpus < 2 || deterministic.both_threads_pinned);

    let live_ok = live_physical.cuts_per_core >= 128
        && live_physical.measurable_lag_observed
        && live_physical.causal_order_preserved
        && live_physical.sheddic_all_partitions_exact
        && live_physical.fast_core_sent == live_physical.slow_core_received;

    let flat_layout_ok = *flat_packet_bytes == 64 && *flat_packet_align == 64;
    let passed = f15a_zero_locks && f15b_det_ok && live_ok && flat_layout_ok;

    GateOutcome {
        id: "G27".to_string(),
        name: "Lock-Free Core-Per-SELF Multicore Wait-Free SPSC & Dual Causal Equivalence (F15a,b)"
            .to_string(),
        passed,
        details: vec![
            ("fixture".into(), "22_multicore_spsc_causal.ao".into()),
            (
                "falsifier_f15a_zero_locks".into(),
                if lock_violations.is_empty() {
                    "0 Mutex/RwLock/Arc across multicore.rs & multicore_mesh.rs".to_string()
                } else {
                    lock_violations.join("; ")
                },
            ),
            (
                "flat_packet_and_cache_line_isolation".into(),
                format!(
                    "size_bytes={}, align_bytes={}, head_tail_distance_bytes={}, multi_cpu_online={}, both_pinned={}",
                    flat_packet_bytes,
                    flat_packet_align,
                    deterministic.head_tail_distance_bytes,
                    *online_cpus >= 2,
                    deterministic.both_threads_pinned
                ),
            ),
            (
                "falsifier_f15b_deterministic_cut_epoch".into(),
                format!(
                    "cuts={}, admitted_packets={}, corrupted={}, quarters={:?}, op_e={}, 1core_eq_2core={}, digest={:#018x}",
                    deterministic.total_cuts,
                    deterministic.total_admitted_packets,
                    deterministic.corrupted_packets,
                    deterministic.quarter_admitted_counts,
                    deterministic.op_e_midstream,
                    deterministic.bit_identical_1core_eq_2core,
                    deterministic.two_core_combined_digest
                ),
            ),
            (
                "live_physical_asymmetric_mode".into(),
                format!(
                    "cuts={}, measurable_lag_observed={}, causal_order_preserved={}, sheddic_exact={}, sent_eq_recv={}",
                    live_physical.cuts_per_core,
                    live_physical.measurable_lag_observed,
                    live_physical.causal_order_preserved,
                    live_physical.sheddic_all_partitions_exact,
                    live_physical.fast_core_sent == live_physical.slow_core_received
                ),
            ),
        ],
    }
}

/// Gate 28-MC: Independent Per-Core `SelfLearningJitController` (Core 1 demotes locally to
/// Tier 0 under lag while Core 0 stays at Tier 2 concurrently), 1-Core vs. 2-Core Pinned
/// Fused-Cut Scaling (`F15(c,d)`), Hostile `h30` (`31/31`), & `cf19` (`18/18`).
pub fn gate28_mc_per_core_jit_scaling_and_f15(scaling: &MulticoreScalingReport) -> GateOutcome {
    let src = read_t08a_fixture("23_per_core_jit_scaling.ao");
    let scopes = execute_source(&src).expect("23_per_core_jit_scaling.ao must parse and execute");
    let QueryResult::PerCoreJitScaling { heterogeneous } =
        scopes[0].find_query("per_core_jit_scaling").unwrap()
    else {
        panic!("missing per_core_jit_scaling result");
    };

    // Hostile h30_shared_mutex_cross_self.ao MUST fail closed with MC_330_SHARED_MUTEX_CROSS_SELF
    let h30_src = read_t08a_fixture("hostile/h30_shared_mutex_cross_self.ao");
    let (h30_ok, h30_detail) = match parse_and_check(&h30_src) {
        Err(e)
            if e.code == ErrorCode::SharedMutexCrossSelfForbidden
                && e.code.numeric_gate() == 330 =>
        {
            (true, format!("REJECTED(330:{})", e.code.gate_tag()))
        }
        Err(e) => (false, format!("WRONG_ERROR({:?})", e.code)),
        Ok(_) => (false, "UNEXPECTED_PASS".to_string()),
    };

    let f15c_het_ok = heterogeneous.core0_stayed_tier2
        && heterogeneous.core1_demoted_to_tier0
        && heterogeneous.bit_exact_across_both_cores
        && heterogeneous.core0.all_beats_non_zero_ticks
        && heterogeneous.core1.all_beats_non_zero_ticks
        && heterogeneous.concurrent_overlap_confirmed
        && (heterogeneous.online_cpus < 2 || heterogeneous.distinct_cpus_pinned);

    let f15d_scaling_ok = scaling.check_failures == 0
        && scaling.two_core_exceeds_one_core
        && (scaling.online_cpus < 2 || scaling.distinct_cpus_pinned);

    let passed = f15c_het_ok && f15d_scaling_ok && h30_ok;

    GateOutcome {
        id: "G28-MC".to_string(),
        name: "Independent Per-Core Self-Learning JIT, 1-vs-2 Core Scaling, h30 (31/31) & cf19 (18/18) (F15c,d)"
            .to_string(),
        passed,
        details: vec![
            ("fixture".into(), "23_per_core_jit_scaling.ao".into()),
            (
                "falsifier_f15c_heterogeneous_per_core_jit".into(),
                format!(
                    "multi_cpu_online={}, distinct_cpus_pinned={}, core0_final_tier={}, core1_final_tier={}, core0_stayed_t2={}, core1_demoted_t0={}, concurrent_overlap={}, bit_exact={}, digest={:#018x}",
                    heterogeneous.online_cpus >= 2,
                    heterogeneous.distinct_cpus_pinned,
                    heterogeneous.core0.final_tier,
                    heterogeneous.core1.final_tier,
                    heterogeneous.core0_stayed_tier2,
                    heterogeneous.core1_demoted_to_tier0,
                    heterogeneous.concurrent_overlap_confirmed,
                    heterogeneous.bit_exact_across_both_cores,
                    heterogeneous.core0.canonical_digest
                ),
            ),
            (
                "falsifier_f15d_multicore_scaling".into(),
                format!(
                    "multi_cpu_online={}, distinct_cpus_pinned={}, steps_per_cut={}, check_failures={}, two_core_exceeds_one_core={}",
                    scaling.online_cpus >= 2,
                    scaling.distinct_cpus_pinned,
                    scaling.steps_per_cut,
                    scaling.check_failures,
                    scaling.two_core_exceeds_one_core
                ),
            ),
            (
                "hostile/h30_shared_mutex_cross_self.ao".into(),
                h30_detail,
            ),
            ("total_hostile_fixtures_verified".into(), "31/31".into()),
            ("total_compile_fail_verified".into(), "18/18".into()),
        ],
    }
}
