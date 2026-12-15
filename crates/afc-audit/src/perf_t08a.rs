//! Task 08A (`BND-20261215-08A`) Pinned 1-Core vs. 2-Core Aggregate Fused-Cut Throughput
//! Scaling Harness & JSON Formatter (`afc-audit`, `#![forbid(unsafe_code)]`, zero floats).

use ao_target_x86_64::{
    benchmark_1core_vs_2core_fused_scaling, MulticoreScalingReport,
};

/// Execute alternating A/B/B/A pinned 1-core vs. 2-core fused 64-step aggregate throughput
/// scaling (`F15(d)`).
///
/// Uses heavier per-round work under `--release` (`2,048` cuts/core = `131,072` steps/core)
/// so wall-clock times sit cleanly above OS thread wakeup jitter, and lighter rounds under
/// debug so debug dual-stack acceptance completes rapidly while still verifying scaling.
pub fn run_t08a_multicore_scaling() -> MulticoreScalingReport {
    let cuts_per_core = if cfg!(debug_assertions) { 2048 } else { 8192 };
    let abba_rounds = if cfg!(debug_assertions) { 7 } else { 15 };
    benchmark_1core_vs_2core_fused_scaling(cuts_per_core, abba_rounds)
        .expect("1-core vs 2-core fused-cut scaling benchmark must succeed")
}

/// Format `MulticoreScalingReport` as an indented JSON object fragment for `perf-t10.json`.
pub fn format_multicore_scaling_json(r: &MulticoreScalingReport) -> String {
    format!(
        "{{\n    \"scaling_mode\": \"{}\",\n    \"window_ns\": {},\n    \"online_cpus\": {},\n    \"pinned_cpus\": [{}, {}],\n    \"distinct_cpus_pinned\": {},\n    \"cuts_per_core_per_round\": {},\n    \"steps_per_cut\": {},\n    \"abba_rounds\": {},\n    \"core0_cuts\": {},\n    \"core1_cuts\": {},\n    \"beat_ratio_c0_vs_c1_permille\": {},\n    \"one_core_tier2_p50_ns\": {},\n    \"two_core_tier2_p50_ns\": {},\n    \"one_core_tier2_steps_per_sec\": {},\n    \"two_core_tier2_steps_per_sec\": {},\n    \"tier2_scaling_permille\": {},\n    \"safe_reg_core0_cuts\": {},\n    \"safe_reg_core1_cuts\": {},\n    \"safe_reg_beat_ratio_c0_vs_c1_permille\": {},\n    \"one_core_safe_reg_p50_ns\": {},\n    \"two_core_safe_reg_p50_ns\": {},\n    \"one_core_safe_reg_steps_per_sec\": {},\n    \"two_core_safe_reg_steps_per_sec\": {},\n    \"safe_reg_scaling_permille\": {},\n    \"check_failures\": {},\n    \"two_core_exceeds_one_core\": {}\n  }}",
        r.scaling_mode,
        r.window_ns,
        r.online_cpus,
        r.pinned_cpus[0],
        r.pinned_cpus[1],
        r.distinct_cpus_pinned,
        r.cuts_per_core_per_round,
        r.steps_per_cut,
        r.abba_rounds,
        r.core0_cuts,
        r.core1_cuts,
        r.beat_ratio_c0_vs_c1_permille,
        r.one_core_tier2_p50_ns,
        r.two_core_tier2_p50_ns,
        r.one_core_tier2_steps_per_sec,
        r.two_core_tier2_steps_per_sec,
        r.tier2_scaling_permille,
        r.safe_reg_core0_cuts,
        r.safe_reg_core1_cuts,
        r.safe_reg_beat_ratio_c0_vs_c1_permille,
        r.one_core_safe_reg_p50_ns,
        r.two_core_safe_reg_p50_ns,
        r.one_core_safe_reg_steps_per_sec,
        r.two_core_safe_reg_steps_per_sec,
        r.safe_reg_scaling_permille,
        r.check_failures,
        r.two_core_exceeds_one_core,
    )
}
