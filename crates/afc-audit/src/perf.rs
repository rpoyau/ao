//! PERF-01 Apples-to-Apples Multi-Tier 64-Call Mixed-Input A/B/B/A Benchmark Harness
//! (`afc-audit`, Task 06 R01 / `BND-20261215-06-R01` / Falsifiers F1 & F9).
//!
//! Strictly `#![forbid(unsafe_code)]`, zero floats (exact integer nanoseconds & permille ratios).
//! Measures FIVE engines side-by-side across all 5 mixed-input classes (`equal_pos_pos`,
//! `opposite_pos_neg`, `hinge_0h`, `dwell_0d`, `live_dn02`) plus `immediate_return` and
//! `skip_call` controls in alternating `A/B/B/A` order:
//! 1. Safe `afc-core` (`BlindNode` full struct, pre-initialized in place — zero stack memset)
//! 2. Safe `afc-core` (`BlindRegPair` register-word reference — apples-to-apples vs. RX!)
//! 3. Tier 0 `RX` (Portable SWAR baseline — ZERO `POPCNT`, ZERO VEX)
//! 4. Tier 1 `RX` (Learned `POPCNT` — hardware `POPCNT`, ZERO VEX)
//! 5. Tier 2 `RX` (Learned `BMI1`/`BMI2` — VEX `andn`/`shlx`/`shrx` + `POPCNT` + `cmovg`)
//!
//! Also logs honest quarantined passive `/observe/rapl` `Q_ext` status (`V04 = 304`).

use std::fs;
use std::hint::black_box;
use std::time::Instant;

use afc_core::{
    adm_mask_from_boundary, dn02_clip_word_safe, encode_reg_step_op, fused_dn02_batch_safe,
    step_fused_cut_safe, step_state_word_safe, BlindNode, BlindRegPair, BoundaryAdmissibility,
    CarrierAtom, CommitTrace, DwellZero, HingeZero, LocalContrast, OctalAnchor, OrderedCarrier,
    Q4Axis, ScopeId, StepOutcome, REG_STEP_DWELL, REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
};
use ao_target_x86_64::multicore::{allowed_cpus_in_process_mask, AffinityRestoreGuard};
use ao_target_x86_64::{
    probe_rapl_passive, run_live_hw_tier0_closed_loop, sample_rapl_delta_passive,
    FusedTierKernelBundle, HwCtlThresholds, JitTier, LiveHwLoopReport, MulticoreScalingReport,
    RaplDeltaReport, RaplStatus, TierKernelBundle, TritRegisterWord,
};
use aod_observe::evaluate_window_clip_from_trace;

use crate::perf_t08a::{format_multicore_scaling_json, run_t08a_multicore_scaling};
use crate::perf_t08b::{run_t08b_mem_store_perf, T08bMemStorePerfSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputClass {
    EqualPosPos,
    OppositePosNeg,
    Hinge0H,
    Dwell0D,
    LiveDn02,
}

impl InputClass {
    pub const ALL: [Self; 5] = [
        Self::EqualPosPos,
        Self::OppositePosNeg,
        Self::Hinge0H,
        Self::Dwell0D,
        Self::LiveDn02,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::EqualPosPos => "equal_pos_pos",
            Self::OppositePosNeg => "opposite_pos_neg",
            Self::Hinge0H => "hinge_0h",
            Self::Dwell0D => "dwell_0d",
            Self::LiveDn02 => "live_dn02",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SeriesStats {
    pub p50_ns: u64,
    pub p99_ns: u64,
    pub min_ns: u64,
    pub max_ns: u64,
    pub samples: usize,
}

#[derive(Debug, Clone)]
pub struct ClassPerfSummary {
    pub class_name: String,
    pub single_candidate: SeriesStats,
    pub single_safe_reg: SeriesStats,
    pub single_tier0_rx: SeriesStats,
    pub single_tier1_rx: SeriesStats,
    pub single_tier2_rx: SeriesStats,
    pub single_immediate_return: SeriesStats,
    pub single_skip_call: SeriesStats,
    pub batch64_candidate: SeriesStats,
    pub batch64_safe_reg: SeriesStats,
    pub batch64_tier0_rx: SeriesStats,
    pub batch64_tier1_rx: SeriesStats,
    pub batch64_tier2_rx: SeriesStats,
    pub batch64_immediate_return: SeriesStats,
    pub batch64_skip_call: SeriesStats,
    pub batch64_per_call_p50_ns: u64,
    pub safe_reg_batch64_per_call_p50_ns: u64,
    pub tier0_rx_batch64_per_call_p50_ns: u64,
    pub tier1_rx_batch64_per_call_p50_ns: u64,
    pub tier2_rx_batch64_per_call_p50_ns: u64,
    pub batch64_immediate_return_per_call_p50_ns: u64,
    pub tier2_vs_safe_reg_permille: u64,
    pub tier2_vs_safe_node_permille: u64,
    pub tier2_vs_tier0_permille: u64,
    pub abba_rounds: usize,
    pub checked_calls_per_batch: usize,
    pub check_failures: u64,
    pub safe_reg_check_failures: u64,
    pub tier0_check_failures: u64,
    pub tier1_check_failures: u64,
    pub tier2_check_failures: u64,
}

#[derive(Debug, Clone)]
pub struct FusedClassPerfSummary {
    pub class_name: String,
    pub steps_per_cut: usize,
    pub abba_rounds: usize,
    pub cut_safe_node: SeriesStats,
    pub cut_safe_reg_fused: SeriesStats,
    pub cut_tier0_fused_rx: SeriesStats,
    pub cut_tier1_fused_rx: SeriesStats,
    pub cut_tier2_fused_rx: SeriesStats,
    pub cut_immediate_return: SeriesStats,
    pub cut_skip_call: SeriesStats,
    pub amortized_per_step_tenths_ns_safe_node: u64,
    pub amortized_per_step_tenths_ns_safe_reg: u64,
    pub amortized_per_step_tenths_ns_tier0: u64,
    pub amortized_per_step_tenths_ns_tier1: u64,
    pub amortized_per_step_tenths_ns_tier2: u64,
    pub amortized_per_step_p50_ns_tier2: u64,
    pub tier2_vs_safe_reg_permille: u64,
    pub tier2_vs_safe_node_permille: u64,
    pub tier2_vs_tier0_permille: u64,
    pub check_failures_safe_node: u64,
    pub check_failures_safe_reg: u64,
    pub check_failures_tier0: u64,
    pub check_failures_tier1: u64,
    pub check_failures_tier2: u64,
}

#[derive(Debug, Clone)]
pub struct Perf01Report {
    pub schema: String,
    pub bundle_id: String,
    pub build_profile: String,
    pub cpu_affinity_list: String,
    pub cpu_affinity_pinned_single_core: bool,
    pub single_core_pin_cpu: usize,
    pub methodology: String,
    pub order_schedule: String,
    pub warmup_rounds: usize,
    pub measured_rounds: usize,
    pub hardcoded_cross_host_tick_ceiling: bool,
    pub tier0_sha256: String,
    pub tier1_sha256: String,
    pub tier2_sha256: String,
    pub fused_tier0_sha256: String,
    pub fused_tier1_sha256: String,
    pub fused_tier2_sha256: String,
    pub rx_maps_transition: String,
    pub fused_rx_maps_transition: String,
    pub rapl_status_tag: String,
    pub rapl_errno: Option<i32>,
    pub rapl_v04_passive_only: bool,
    pub rapl_delta: RaplDeltaReport,
    pub live_hw_loop: LiveHwLoopReport,
    pub multicore_scaling: MulticoreScalingReport,
    pub classes: Vec<ClassPerfSummary>,
    pub fused_classes: Vec<FusedClassPerfSummary>,
    pub opposite_vs_equal_batch64_permille: u64,
    pub safe_reg_opposite_vs_equal_batch64_permille: u64,
    pub tier0_opposite_vs_equal_batch64_permille: u64,
    pub tier1_opposite_vs_equal_batch64_permille: u64,
    pub tier2_opposite_vs_equal_batch64_permille: u64,
    pub fused_safe_reg_opp_vs_eq_permille: u64,
    pub fused_tier0_opp_vs_eq_permille: u64,
    pub fused_tier1_opp_vs_eq_permille: u64,
    pub fused_tier2_opp_vs_eq_permille: u64,
    pub no_opposite_sign_cliff: bool,
    pub all_tiers_no_opposite_sign_cliff: bool,
    pub fused_all_tiers_no_opposite_sign_cliff: bool,
    pub fused_all_tiers_zero_failures: bool,
    pub fused_tier2_below_t06_ffi_floor: bool,
    pub fused_tier2_le_tier0_on_dn02: bool,
    pub distinguishable_from_immediate_return: bool,
    pub release_below_memset_band: bool,
    pub all_checks_zero_failures: bool,
    pub all_tiers_zero_failures: bool,
    pub t08b_mem_store: T08bMemStorePerfSummary,
}

fn fmt_series(st: &SeriesStats) -> String {
    format!(
        "{{\"p50\": {}, \"p99\": {}, \"min\": {}, \"max\": {}, \"samples\": {}}}",
        st.p50_ns, st.p99_ns, st.min_ns, st.max_ns, st.samples
    )
}

impl Perf01Report {
    pub fn to_json(&self) -> String {
        let mut s = String::new();
        s.push_str("{\n");
        s.push_str(&format!("  \"schema\": \"{}\",\n", self.schema));
        s.push_str(&format!("  \"bundle_id\": \"{}\",\n", self.bundle_id));
        s.push_str(&format!(
            "  \"build_profile\": \"{}\",\n",
            self.build_profile
        ));
        s.push_str(&format!(
            "  \"cpu_affinity_list\": \"{}\",\n",
            self.cpu_affinity_list
        ));
        s.push_str(&format!(
            "  \"cpu_affinity_pinned_single_core\": {},\n",
            self.cpu_affinity_pinned_single_core
        ));
        s.push_str(&format!("  \"single_core_pin_cpu\": {},\n", self.single_core_pin_cpu));
        s.push_str(&format!("  \"methodology\": \"{}\",\n", self.methodology));
        s.push_str(&format!(
            "  \"order_schedule\": \"{}\",\n",
            self.order_schedule
        ));
        s.push_str(&format!("  \"warmup_rounds\": {},\n", self.warmup_rounds));
        s.push_str(&format!(
            "  \"measured_rounds\": {},\n",
            self.measured_rounds
        ));
        s.push_str(&format!(
            "  \"hardcoded_cross_host_tick_ceiling\": {},\n",
            self.hardcoded_cross_host_tick_ceiling
        ));
        s.push_str(&format!("  \"tier0_sha256\": \"{}\",\n", self.tier0_sha256));
        s.push_str(&format!("  \"tier1_sha256\": \"{}\",\n", self.tier1_sha256));
        s.push_str(&format!("  \"tier2_sha256\": \"{}\",\n", self.tier2_sha256));
        s.push_str(&format!(
            "  \"rx_maps_transition\": \"{}\",\n",
            self.rx_maps_transition
        ));
        s.push_str(&format!(
            "  \"rapl_q_ext\": {{\"status\": \"{}\", \"errno\": {}, \"v04_passive_only\": {}}},\n",
            self.rapl_status_tag,
            match self.rapl_errno {
                Some(e) => e.to_string(),
                None => "null".to_string(),
            },
            self.rapl_v04_passive_only
        ));
        s.push_str(&format!(
            "  \"opposite_vs_equal_batch64_permille\": {},\n",
            self.opposite_vs_equal_batch64_permille
        ));
        s.push_str(&format!(
            "  \"safe_reg_opposite_vs_equal_batch64_permille\": {},\n",
            self.safe_reg_opposite_vs_equal_batch64_permille
        ));
        s.push_str(&format!(
            "  \"tier0_opposite_vs_equal_batch64_permille\": {},\n",
            self.tier0_opposite_vs_equal_batch64_permille
        ));
        s.push_str(&format!(
            "  \"tier1_opposite_vs_equal_batch64_permille\": {},\n",
            self.tier1_opposite_vs_equal_batch64_permille
        ));
        s.push_str(&format!(
            "  \"tier2_opposite_vs_equal_batch64_permille\": {},\n",
            self.tier2_opposite_vs_equal_batch64_permille
        ));
        s.push_str(&format!(
            "  \"no_opposite_sign_cliff\": {},\n",
            self.no_opposite_sign_cliff
        ));
        s.push_str(&format!(
            "  \"all_tiers_no_opposite_sign_cliff\": {},\n",
            self.all_tiers_no_opposite_sign_cliff
        ));
        s.push_str(&format!(
            "  \"distinguishable_from_immediate_return\": {},\n",
            self.distinguishable_from_immediate_return
        ));
        s.push_str(&format!(
            "  \"release_below_memset_band\": {},\n",
            self.release_below_memset_band
        ));
        s.push_str(&format!(
            "  \"all_checks_zero_failures\": {},\n",
            self.all_checks_zero_failures
        ));
        s.push_str(&format!(
            "  \"all_tiers_zero_failures\": {},\n",
            self.all_tiers_zero_failures
        ));
        s.push_str("  \"classes\": [\n");
        for (i, c) in self.classes.iter().enumerate() {
            let comma = if i + 1 < self.classes.len() { "," } else { "" };
            s.push_str("    {\n");
            s.push_str(&format!("      \"class\": \"{}\",\n", c.class_name));
            s.push_str(&format!("      \"abba_rounds\": {},\n", c.abba_rounds));
            s.push_str(&format!(
                "      \"checked_calls_per_batch\": {},\n",
                c.checked_calls_per_batch
            ));
            s.push_str(&format!(
                "      \"check_failures\": {{\"safe_node\": {}, \"safe_reg\": {}, \"tier0_rx\": {}, \"tier1_rx\": {}, \"tier2_rx\": {}}},\n",
                c.check_failures,
                c.safe_reg_check_failures,
                c.tier0_check_failures,
                c.tier1_check_failures,
                c.tier2_check_failures
            ));
            s.push_str(&format!(
                "      \"batch64_per_call_p50_ns\": {{\"safe_node\": {}, \"safe_reg\": {}, \"tier0_rx\": {}, \"tier1_rx\": {}, \"tier2_rx\": {}, \"immediate_return\": {}}},\n",
                c.batch64_per_call_p50_ns,
                c.safe_reg_batch64_per_call_p50_ns,
                c.tier0_rx_batch64_per_call_p50_ns,
                c.tier1_rx_batch64_per_call_p50_ns,
                c.tier2_rx_batch64_per_call_p50_ns,
                c.batch64_immediate_return_per_call_p50_ns
            ));
            s.push_str(&format!(
                "      \"ratios_permille\": {{\"tier2_vs_safe_reg\": {}, \"tier2_vs_safe_node\": {}, \"tier2_vs_tier0\": {}}},\n",
                c.tier2_vs_safe_reg_permille,
                c.tier2_vs_safe_node_permille,
                c.tier2_vs_tier0_permille
            ));
            s.push_str(&format!(
                "      \"single_safe_node_ns\": {},\n",
                fmt_series(&c.single_candidate)
            ));
            s.push_str(&format!(
                "      \"single_safe_reg_ns\": {},\n",
                fmt_series(&c.single_safe_reg)
            ));
            s.push_str(&format!(
                "      \"single_tier0_rx_ns\": {},\n",
                fmt_series(&c.single_tier0_rx)
            ));
            s.push_str(&format!(
                "      \"single_tier1_rx_ns\": {},\n",
                fmt_series(&c.single_tier1_rx)
            ));
            s.push_str(&format!(
                "      \"single_tier2_rx_ns\": {},\n",
                fmt_series(&c.single_tier2_rx)
            ));
            s.push_str(&format!(
                "      \"single_immediate_return_ns\": {},\n",
                fmt_series(&c.single_immediate_return)
            ));
            s.push_str(&format!(
                "      \"single_skip_call_ns\": {},\n",
                fmt_series(&c.single_skip_call)
            ));
            s.push_str(&format!(
                "      \"batch64_safe_node_ns\": {},\n",
                fmt_series(&c.batch64_candidate)
            ));
            s.push_str(&format!(
                "      \"batch64_safe_reg_ns\": {},\n",
                fmt_series(&c.batch64_safe_reg)
            ));
            s.push_str(&format!(
                "      \"batch64_tier0_rx_ns\": {},\n",
                fmt_series(&c.batch64_tier0_rx)
            ));
            s.push_str(&format!(
                "      \"batch64_tier1_rx_ns\": {},\n",
                fmt_series(&c.batch64_tier1_rx)
            ));
            s.push_str(&format!(
                "      \"batch64_tier2_rx_ns\": {},\n",
                fmt_series(&c.batch64_tier2_rx)
            ));
            s.push_str(&format!(
                "      \"batch64_immediate_return_ns\": {},\n",
                fmt_series(&c.batch64_immediate_return)
            ));
            s.push_str(&format!(
                "      \"batch64_skip_call_ns\": {}\n",
                fmt_series(&c.batch64_skip_call)
            ));
            s.push_str(&format!("    }}{}\n", comma));
        }
        s.push_str("  ],\n");
        s.push_str(&format!(
            "  \"fused_tier0_sha256\": \"{}\",\n",
            self.fused_tier0_sha256
        ));
        s.push_str(&format!(
            "  \"fused_tier1_sha256\": \"{}\",\n",
            self.fused_tier1_sha256
        ));
        s.push_str(&format!(
            "  \"fused_tier2_sha256\": \"{}\",\n",
            self.fused_tier2_sha256
        ));
        s.push_str(&format!(
            "  \"fused_rx_maps_transition\": \"{}\",\n",
            self.fused_rx_maps_transition
        ));
        s.push_str(&format!(
            "  \"fused_opposite_vs_equal_permille\": {{\"safe_reg\": {}, \"tier0_rx\": {}, \"tier1_rx\": {}, \"tier2_rx\": {}}},\n",
            self.fused_safe_reg_opp_vs_eq_permille,
            self.fused_tier0_opp_vs_eq_permille,
            self.fused_tier1_opp_vs_eq_permille,
            self.fused_tier2_opp_vs_eq_permille
        ));
        s.push_str(&format!(
            "  \"fused_all_tiers_no_opposite_sign_cliff\": {},\n",
            self.fused_all_tiers_no_opposite_sign_cliff
        ));
        s.push_str(&format!(
            "  \"fused_all_tiers_zero_failures\": {},\n",
            self.fused_all_tiers_zero_failures
        ));
        s.push_str(&format!(
            "  \"fused_tier2_below_t06_ffi_floor\": {},\n",
            self.fused_tier2_below_t06_ffi_floor
        ));
        s.push_str(&format!(
            "  \"fused_tier2_le_tier0_on_dn02\": {},\n",
            self.fused_tier2_le_tier0_on_dn02
        ));
        s.push_str("  \"fused_cut_64_classes\": [\n");
        for (i, fc) in self.fused_classes.iter().enumerate() {
            let comma = if i + 1 < self.fused_classes.len() { "," } else { "" };
            s.push_str("    {\n");
            s.push_str(&format!("      \"class\": \"{}\",\n", fc.class_name));
            s.push_str(&format!("      \"steps_per_cut\": {},\n", fc.steps_per_cut));
            s.push_str(&format!("      \"abba_rounds\": {},\n", fc.abba_rounds));
            s.push_str(&format!(
                "      \"check_failures\": {{\"safe_node\": {}, \"safe_reg\": {}, \"tier0_rx\": {}, \"tier1_rx\": {}, \"tier2_rx\": {}}},\n",
                fc.check_failures_safe_node,
                fc.check_failures_safe_reg,
                fc.check_failures_tier0,
                fc.check_failures_tier1,
                fc.check_failures_tier2
            ));
            s.push_str(&format!(
                "      \"amortized_per_step_tenths_ns\": {{\"safe_node\": {}, \"safe_reg\": {}, \"tier0_rx\": {}, \"tier1_rx\": {}, \"tier2_rx\": {}}},\n",
                fc.amortized_per_step_tenths_ns_safe_node,
                fc.amortized_per_step_tenths_ns_safe_reg,
                fc.amortized_per_step_tenths_ns_tier0,
                fc.amortized_per_step_tenths_ns_tier1,
                fc.amortized_per_step_tenths_ns_tier2
            ));
            s.push_str(&format!(
                "      \"amortized_per_step_p50_ns_tier2\": {},\n",
                fc.amortized_per_step_p50_ns_tier2
            ));
            s.push_str(&format!(
                "      \"ratios_permille\": {{\"tier2_vs_safe_reg\": {}, \"tier2_vs_safe_node\": {}, \"tier2_vs_tier0\": {}}},\n",
                fc.tier2_vs_safe_reg_permille,
                fc.tier2_vs_safe_node_permille,
                fc.tier2_vs_tier0_permille
            ));
            s.push_str(&format!(
                "      \"cut64_safe_node_ns\": {},\n",
                fmt_series(&fc.cut_safe_node)
            ));
            s.push_str(&format!(
                "      \"cut64_safe_reg_fused_ns\": {},\n",
                fmt_series(&fc.cut_safe_reg_fused)
            ));
            s.push_str(&format!(
                "      \"cut64_tier0_fused_rx_ns\": {},\n",
                fmt_series(&fc.cut_tier0_fused_rx)
            ));
            s.push_str(&format!(
                "      \"cut64_tier1_fused_rx_ns\": {},\n",
                fmt_series(&fc.cut_tier1_fused_rx)
            ));
            s.push_str(&format!(
                "      \"cut64_tier2_fused_rx_ns\": {},\n",
                fmt_series(&fc.cut_tier2_fused_rx)
            ));
            s.push_str(&format!(
                "      \"cut64_immediate_return_ns\": {},\n",
                fmt_series(&fc.cut_immediate_return)
            ));
            s.push_str(&format!(
                "      \"cut64_skip_call_ns\": {}\n",
                fmt_series(&fc.cut_skip_call)
            ));
            s.push_str(&format!("    }}{}\n", comma));
        }
        s.push_str("  ],\n");
        s.push_str(&format!(
            "  \"rapl_delta_probe\": {{\"status\": \"{}\", \"path\": \"{}\", \"errno\": {}, \"delta_uj\": {}, \"v04_passive_only\": {}, \"v04_digest_on_eq_off\": {}, \"digest_on\": \"{:#018x}\"}},\n",
            self.rapl_delta.status_tag,
            self.rapl_delta.path,
            match self.rapl_delta.errno {
                Some(e) => e.to_string(),
                None => "null".to_string(),
            },
            match self.rapl_delta.delta_uj {
                Some(d) => d.to_string(),
                None => "null".to_string(),
            },
            self.rapl_delta.v04_passive_only,
            self.rapl_delta.v04_digest_on_eq_off,
            self.rapl_delta.digest_on
        ));
        s.push_str("  \"live_hw_tier0_loop\": {\n");
        s.push_str(&format!(
            "    \"ref_ticks_per_fused_cut\": {},\n",
            self.live_hw_loop.ref_ticks_per_fused_cut
        ));
        s.push_str(&format!(
            "    \"tier_trajectory\": {:?},\n",
            self.live_hw_loop.tier_trajectory
        ));
        s.push_str(&format!(
            "    \"promoted_to_tier2\": {},\n",
            self.live_hw_loop.promoted_to_tier2
        ));
        s.push_str(&format!(
            "    \"demoted_under_controlled_lag\": {},\n",
            self.live_hw_loop.demoted_under_controlled_lag
        ));
        s.push_str(&format!(
            "    \"all_beats_non_zero_ticks\": {},\n",
            self.live_hw_loop.all_beats_non_zero_ticks
        ));
        s.push_str(&format!(
            "    \"all_beats_bit_identical\": {},\n",
            self.live_hw_loop.all_beats_bit_identical
        ));
        s.push_str(&format!(
            "    \"canonical_cut_digest\": \"{:#018x}\",\n",
            self.live_hw_loop.canonical_cut_digest
        ));
        s.push_str("    \"beats\": [\n");
        for (bi, b) in self.live_hw_loop.beats.iter().enumerate() {
            let comma = if bi + 1 < self.live_hw_loop.beats.len() { "," } else { "" };
            s.push_str(&format!(
                "      {{\"beat\": {}, \"phase\": \"{}\", \"tier\": \"{}->{}\", \"elapsed_ticks\": {}, \"elapsed_ns\": {}, \"rho_d\": {}, \"r_e\": {}, \"bit_exact\": {}}}{}\n",
                b.beat_index,
                b.phase,
                b.tier_before,
                b.tier_after,
                b.elapsed_ticks,
                b.elapsed_ns,
                b.rho_d,
                b.r_e,
                b.bit_exact_to_safe,
                comma
            ));
        }
        s.push_str("    ]\n");
        s.push_str("  },\n");
        s.push_str(&format!(
            "  \"multicore_scaling\": {},\n",
            format_multicore_scaling_json(&self.multicore_scaling)
        ));
        s.push_str(&self.t08b_mem_store.to_json_fragment());
        s.push('\n');
        s.push_str("}\n");
        s
    }
}

/// Read actual process CPU affinity list from `/proc/self/status` (`#![forbid(unsafe_code)]`).
fn read_cpu_affinity_status() -> String {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Cpus_allowed_list:") {
                return rest.trim().to_string();
            }
        }
    }
    "unknown".to_string()
}

/// Hot Safe `afc-core` (`BlindNode`) step operating strictly IN-PLACE over pre-initialized state.
///
/// Falsifier F1 enforces zero stack-zeroing constructors inside this function.
#[inline(never)]
fn candidate_call(
    class: InputClass,
    adm: &BoundaryAdmissibility,
    dn02_trace: &CommitTrace,
    node: &mut BlindNode,
    trace: &mut CommitTrace,
) -> u64 {
    node.reset_in_place();
    trace.clear_in_place();
    match black_box(class) {
        InputClass::EqualPosPos => {
            let a = node.step_edge(adm, Q4Axis::E1, LocalContrast::Pos, trace);
            let b = node.step_edge(adm, Q4Axis::E1, LocalContrast::Pos, trace);
            u64::from(
                a == StepOutcome::Committed
                    && b == StepOutcome::Committed
                    && node.vertex.bits() == 0,
            )
        }
        InputClass::OppositePosNeg => {
            let a = node.step_edge(adm, Q4Axis::E1, LocalContrast::Pos, trace);
            let b = node.step_edge(adm, Q4Axis::E1, LocalContrast::Neg, trace);
            u64::from(
                a == StepOutcome::Committed
                    && b == StepOutcome::Committed
                    && node.vertex.bits() == 0,
            )
        }
        InputClass::Hinge0H => {
            let a = node.step_hinge(adm, HingeZero, trace);
            u64::from(a == StepOutcome::Committed && node.carrier.ledger_counts().hinge == 1)
        }
        InputClass::Dwell0D => {
            let a = node.step_dwell(adm, DwellZero, trace);
            let b = node.step_dwell(adm, DwellZero, trace);
            u64::from(
                a == StepOutcome::Committed
                    && b == StepOutcome::Committed
                    && node.active_dwell_burst == 2
                    && trace.is_empty(),
            )
        }
        InputClass::LiveDn02 => {
            let c6 = evaluate_window_clip_from_trace(dn02_trace, 6, 18);
            u64::from(c6.conserved_3a && c6.pressure_p == 18 && c6.overhang_q_d == 9)
        }
    }
}

#[inline(never)]
fn immediate_return_control(_class: InputClass) -> u64 {
    black_box(1u64)
}

/// Apples-to-apples Safe `afc-core` register-word reference step (`BlindRegPair` + `dn02_clip_word_safe`).
#[inline(never)]
fn safe_reg_candidate_call(
    class: InputClass,
    seed: BlindRegPair,
    adm_mask: u64,
    dn02_word: u64,
    expected_pair: BlindRegPair,
    expected_dn02: u64,
) -> u64 {
    let s0 = black_box(seed);
    match black_box(class) {
        InputClass::EqualPosPos => {
            let s1 = step_state_word_safe(s0, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            let s2 = step_state_word_safe(s1, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            u64::from(s2 == expected_pair)
        }
        InputClass::OppositePosNeg => {
            let s1 = step_state_word_safe(s0, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            let s2 = step_state_word_safe(s1, encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1), adm_mask);
            u64::from(s2 == expected_pair)
        }
        InputClass::Hinge0H => {
            let s1 = step_state_word_safe(s0, encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1), adm_mask);
            u64::from(s1 == expected_pair)
        }
        InputClass::Dwell0D => {
            let s1 = step_state_word_safe(s0, encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1), adm_mask);
            let s2 = step_state_word_safe(s1, encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1), adm_mask);
            u64::from(s2 == expected_pair)
        }
        InputClass::LiveDn02 => {
            let got = dn02_clip_word_safe(black_box(dn02_word), 6);
            u64::from(got == expected_dn02)
        }
    }
}

/// Real stateful Tier 0 / Tier 1 / Tier 2 W^X `RX` kernel invocation (apples-to-apples with `safe_reg_candidate_call`).
#[inline(never)]
fn tier_rx_candidate_call(
    class: InputClass,
    bundle: &TierKernelBundle,
    seed: BlindRegPair,
    adm_mask: u64,
    dn02_word: u64,
    expected_pair: BlindRegPair,
    expected_dn02: u64,
) -> u64 {
    let s0 = black_box(seed);
    match black_box(class) {
        InputClass::EqualPosPos => {
            let s1 = bundle
                .stateful_step
                .step(s0, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            let s2 = bundle
                .stateful_step
                .step(s1, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            u64::from(s2 == expected_pair)
        }
        InputClass::OppositePosNeg => {
            let s1 = bundle
                .stateful_step
                .step(s0, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            let s2 = bundle
                .stateful_step
                .step(s1, encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1), adm_mask);
            u64::from(s2 == expected_pair)
        }
        InputClass::Hinge0H => {
            let s1 = bundle
                .stateful_step
                .step(s0, encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1), adm_mask);
            u64::from(s1 == expected_pair)
        }
        InputClass::Dwell0D => {
            let s1 = bundle
                .stateful_step
                .step(s0, encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1), adm_mask);
            let s2 = bundle
                .stateful_step
                .step(s1, encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1), adm_mask);
            u64::from(s2 == expected_pair)
        }
        InputClass::LiveDn02 => {
            let got = bundle.dn02_clip.clip(black_box(dn02_word), 6);
            u64::from(got == expected_dn02)
        }
    }
}

macro_rules! unroll_64_checked {
    ($call:expr, $failures:ident) => {{
        macro_rules! step8 {
            () => {
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
                if black_box($call) != 1 { $failures += 1; }
            };
        }
        step8!();
        step8!();
        step8!();
        step8!();
        step8!();
        step8!();
        step8!();
        step8!();
    }};
}

fn summarize(samples: &mut [u64]) -> SeriesStats {
    samples.sort_unstable();
    let n = samples.len();
    let p50 = samples[n / 2];
    let p99 = samples[(n * 99) / 100];
    SeriesStats {
        p50_ns: p50,
        p99_ns: p99,
        min_ns: samples[0],
        max_ns: samples[n - 1],
        samples: n,
    }
}

fn build_dn02_probe_trace_and_word() -> (CommitTrace, TritRegisterWord) {
    let adm = BoundaryAdmissibility::UNIFORM_OPEN;
    let mut node = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(1));
    let mut tr = CommitTrace::new();
    let mut c = OrderedCarrier::empty();
    for _ in 0..4 {
        let _ = node.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut tr);
        c.push(CarrierAtom::POS);
    }
    for _ in 0..5 {
        let _ = node.step_edge(&adm, Q4Axis::E2, LocalContrast::Neg, &mut tr);
        c.push(CarrierAtom::NEG);
    }
    let word = TritRegisterWord::encode_ordered_carrier(&c).unwrap();
    (tr, word)
}

fn compute_expected_pair(class: InputClass, seed: BlindRegPair, adm_mask: u64) -> BlindRegPair {
    match class {
        InputClass::EqualPosPos => {
            let s1 = step_state_word_safe(seed, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            step_state_word_safe(s1, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask)
        }
        InputClass::OppositePosNeg => {
            let s1 = step_state_word_safe(seed, encode_reg_step_op(REG_STEP_POS, Q4Axis::E1), adm_mask);
            step_state_word_safe(s1, encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1), adm_mask)
        }
        InputClass::Hinge0H => {
            step_state_word_safe(seed, encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1), adm_mask)
        }
        InputClass::Dwell0D => {
            let s1 = step_state_word_safe(seed, encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1), adm_mask);
            step_state_word_safe(s1, encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1), adm_mask)
        }
        InputClass::LiveDn02 => seed,
    }
}

/// Alternate the sign classes as AB then BA. Keep independent round numbers
/// for warmup and sampling, and leave the three other class schedules intact.
fn class_rounds(total: usize) -> impl Iterator<Item = (usize, &'static [InputClass])> {
    use InputClass::{EqualPosPos, OppositePosNeg};
    const AB: &[InputClass] = &[EqualPosPos, OppositePosNeg];
    const BA: &[InputClass] = &[OppositePosNeg, EqualPosPos];
    const ALL: &[InputClass] = &InputClass::ALL;
    let paired = (0..total).map(|r| (r, if r % 2 == 0 { AB } else { BA }));
    let remaining = ALL[2..].iter().flat_map(move |class| {
        (0..total).map(move |r| (r, std::slice::from_ref(class)))
    });
    paired.chain(remaining)
}

#[test]
fn sign_classes_interleave_without_losing_rounds() {
    use InputClass::{EqualPosPos as A, OppositePosNeg as B};
    let rounds: Vec<_> = class_rounds(30)
        .flat_map(|(r, group)| group.iter().map(move |&class| (r, class)))
        .collect();
    for (i, chunk) in rounds[..60].chunks_exact(4).enumerate() {
        let r = 2 * i;
        assert_eq!(chunk, &[(r, A), (r, B), (r + 1, B), (r + 1, A)]);
    }
    for class in InputClass::ALL {
        let indices = rounds.iter().filter_map(|&(r, c)| (class == c).then_some(r));
        assert!(indices.eq(0..30));
    }
}

/// Run the apples-to-apples multi-tier PERF-01 64-call mixed-input A/B/B/A benchmark harness.
pub fn run_perf01_harness() -> Perf01Report {
    // Report the original process mask separately from the verified timing CPU.
    let cpu_affinity_list = read_cpu_affinity_status();
    let cpus = allowed_cpus_in_process_mask();
    let single_core_pin_cpu = *cpus.first().expect("empty PERF-01 affinity mask");
    let affinity = AffinityRestoreGuard::pin(single_core_pin_cpu);
    let cpu_affinity_pinned_single_core = allowed_cpus_in_process_mask() == [single_core_pin_cpu];
    assert!(cpu_affinity_pinned_single_core, "PERF-01 pin lost");

    let adm = BoundaryAdmissibility::UNIFORM_OPEN;
    let reg_adm = adm_mask_from_boundary(&adm);
    let seed = BlindRegPair::from_parts(0b1010, 2, 1, 0b00_11_01);
    let (dn02_trace, dn02_word_obj) = build_dn02_probe_trace_and_word();
    let dn02_word = dn02_word_obj.raw_word();
    let expected_dn02 = dn02_clip_word_safe(dn02_word, 6);

    // Pre-initialized ONCE outside the timed hot loops
    let mut preinit_node = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(1));
    let mut preinit_trace = CommitTrace::new();

    let t0 = TierKernelBundle::compile_for_tier(JitTier::Tier0Portable)
        .expect("Tier 0 W^X compile");
    let t1 =
        TierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt).expect("Tier 1 W^X compile");
    let t2 = TierKernelBundle::compile_for_tier(JitTier::Tier2Bmi).expect("Tier 2 W^X compile");

    let tier0_sha256 = t0.dn02_clip.proof().sha256_hex.clone();
    let tier1_sha256 = t1.dn02_clip.proof().sha256_hex.clone();
    let tier2_sha256 = t2.dn02_clip.proof().sha256_hex.clone();
    let rx_maps_transition = format!(
        "T0:{}->{} T1:{}->{} T2:{}->{} (all_never_rwx={})",
        t0.dn02_clip.proof().perm_before,
        t0.dn02_clip.proof().perm_after,
        t1.dn02_clip.proof().perm_before,
        t1.dn02_clip.proof().perm_after,
        t2.dn02_clip.proof().perm_before,
        t2.dn02_clip.proof().perm_after,
        t0.all_strict_wx() && t1.all_strict_wx() && t2.all_strict_wx()
    );

    // Quarantined passive RAPL Q_ext probe (V04 = 304: never feeds tier logic!)
    let rapl: RaplStatus = probe_rapl_passive();

    let build_profile = if cfg!(debug_assertions) {
        "debug".to_string()
    } else {
        "release".to_string()
    };

    let warmup_rounds = 6usize;
    let measured_rounds = 24usize;

    let mut classes = Vec::new();
    let mut total_node_fail = 0u64;
    let mut total_reg_fail = 0u64;
    let mut total_t0_fail = 0u64;
    let mut total_t1_fail = 0u64;
    let mut total_t2_fail = 0u64;

    // Allocate the seven engine/control series per class before timing.
    let samples = || -> [Vec<u64>; 7] {
        std::array::from_fn(|_| Vec::with_capacity(measured_rounds * 2))
    };
    let expected = InputClass::ALL.map(|class| compute_expected_pair(class, seed, reg_adm));
    let mut unfused = InputClass::ALL.map(|_| (samples(), samples(), [0u64; 5]));
    for (r, group) in class_rounds(warmup_rounds + measured_rounds) {
        let record = r >= warmup_rounds;
        for &class in group {
            let exp_pair = expected[class as usize];
            let (single, batch, failures) = &mut unfused[class as usize];
            let [mut f_node, mut f_reg, mut f_t0, mut f_t1, mut f_t2] = *failures;

            // --- Phase A1 (Safe Node + Safe Reg) ---
            let t = Instant::now();
            if black_box(candidate_call(class, &adm, &dn02_trace, &mut preinit_node, &mut preinit_trace)) != 1 {
                f_node += 1;
            }
            let d_s_node1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                candidate_call(class, &adm, &dn02_trace, &mut preinit_node, &mut preinit_trace),
                f_node
            );
            let d_b_node1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(safe_reg_candidate_call(class, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_reg += 1;
            }
            let d_s_reg1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                safe_reg_candidate_call(class, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_reg
            );
            let d_b_reg1 = t.elapsed().as_nanos() as u64;

            // --- Phase B1 (Tier 0 -> Tier 1 -> Tier 2 -> Controls) ---
            let t = Instant::now();
            if black_box(tier_rx_candidate_call(class, &t0, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_t0 += 1;
            }
            let d_s_t0_1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                tier_rx_candidate_call(class, &t0, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_t0
            );
            let d_b_t0_1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(tier_rx_candidate_call(class, &t1, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_t1 += 1;
            }
            let d_s_t1_1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                tier_rx_candidate_call(class, &t1, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_t1
            );
            let d_b_t1_1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(tier_rx_candidate_call(class, &t2, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_t2 += 1;
            }
            let d_s_t2_1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                tier_rx_candidate_call(class, &t2, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_t2
            );
            let d_b_t2_1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(immediate_return_control(class)) != 1 { f_node += 1; }
            let d_s_imm1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(immediate_return_control(class), f_node);
            let d_b_imm1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            let _ = black_box(1u64);
            let d_s_skip1 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(1u64, f_node);
            let d_b_skip1 = t.elapsed().as_nanos() as u64;

            // --- Phase B2 (Reverse mirror: Controls -> Tier 2 -> Tier 1 -> Tier 0) ---
            let t = Instant::now();
            let _ = black_box(1u64);
            let d_s_skip2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(1u64, f_node);
            let d_b_skip2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(immediate_return_control(class)) != 1 { f_node += 1; }
            let d_s_imm2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(immediate_return_control(class), f_node);
            let d_b_imm2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(tier_rx_candidate_call(class, &t2, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_t2 += 1;
            }
            let d_s_t2_2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                tier_rx_candidate_call(class, &t2, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_t2
            );
            let d_b_t2_2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(tier_rx_candidate_call(class, &t1, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_t1 += 1;
            }
            let d_s_t1_2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                tier_rx_candidate_call(class, &t1, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_t1
            );
            let d_b_t1_2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(tier_rx_candidate_call(class, &t0, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_t0 += 1;
            }
            let d_s_t0_2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                tier_rx_candidate_call(class, &t0, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_t0
            );
            let d_b_t0_2 = t.elapsed().as_nanos() as u64;

            // --- Phase A2 (Safe Reg + Safe Node) ---
            let t = Instant::now();
            if black_box(safe_reg_candidate_call(class, seed, reg_adm, dn02_word, exp_pair, expected_dn02)) != 1 {
                f_reg += 1;
            }
            let d_s_reg2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                safe_reg_candidate_call(class, seed, reg_adm, dn02_word, exp_pair, expected_dn02),
                f_reg
            );
            let d_b_reg2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(candidate_call(class, &adm, &dn02_trace, &mut preinit_node, &mut preinit_trace)) != 1 {
                f_node += 1;
            }
            let d_s_node2 = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            unroll_64_checked!(
                candidate_call(class, &adm, &dn02_trace, &mut preinit_node, &mut preinit_trace),
                f_node
            );
            let d_b_node2 = t.elapsed().as_nanos() as u64;

            *failures = [f_node, f_reg, f_t0, f_t1, f_t2];
            if record {
                let [s_node, s_reg, s_t0, s_t1, s_t2, s_imm, s_skip] = single;
                let [b_node, b_reg, b_t0, b_t1, b_t2, b_imm, b_skip] = batch;
                s_node.extend_from_slice(&[d_s_node1, d_s_node2]);
                s_reg.extend_from_slice(&[d_s_reg1, d_s_reg2]);
                s_t0.extend_from_slice(&[d_s_t0_1, d_s_t0_2]);
                s_t1.extend_from_slice(&[d_s_t1_1, d_s_t1_2]);
                s_t2.extend_from_slice(&[d_s_t2_1, d_s_t2_2]);
                s_imm.extend_from_slice(&[d_s_imm1, d_s_imm2]);
                s_skip.extend_from_slice(&[d_s_skip1, d_s_skip2]);

                b_node.extend_from_slice(&[d_b_node1, d_b_node2]);
                b_reg.extend_from_slice(&[d_b_reg1, d_b_reg2]);
                b_t0.extend_from_slice(&[d_b_t0_1, d_b_t0_2]);
                b_t1.extend_from_slice(&[d_b_t1_1, d_b_t1_2]);
                b_t2.extend_from_slice(&[d_b_t2_1, d_b_t2_2]);
                b_imm.extend_from_slice(&[d_b_imm1, d_b_imm2]);
                b_skip.extend_from_slice(&[d_b_skip1, d_b_skip2]);
            }
        }
    }
    for (class, (single, batch, failures)) in InputClass::ALL.into_iter().zip(unfused) {
        let [mut s_node, mut s_reg, mut s_t0, mut s_t1, mut s_t2, mut s_imm, mut s_skip] = single;
        let [mut b_node, mut b_reg, mut b_t0, mut b_t1, mut b_t2, mut b_imm, mut b_skip] = batch;
        let [f_node, f_reg, f_t0, f_t1, f_t2] = failures;
        total_node_fail += f_node;
        total_reg_fail += f_reg;
        total_t0_fail += f_t0;
        total_t1_fail += f_t1;
        total_t2_fail += f_t2;

        let b_node_st = summarize(&mut b_node);
        let b_reg_st = summarize(&mut b_reg);
        let b_t0_st = summarize(&mut b_t0);
        let b_t1_st = summarize(&mut b_t1);
        let b_t2_st = summarize(&mut b_t2);
        let b_imm_st = summarize(&mut b_imm);
        let b_skip_st = summarize(&mut b_skip);

        let tier2_vs_safe_reg_permille =
            (b_t2_st.p50_ns.saturating_mul(1000)) / b_reg_st.p50_ns.max(1);
        let tier2_vs_safe_node_permille =
            (b_t2_st.p50_ns.saturating_mul(1000)) / b_node_st.p50_ns.max(1);
        let tier2_vs_tier0_permille =
            (b_t2_st.p50_ns.saturating_mul(1000)) / b_t0_st.p50_ns.max(1);

        classes.push(ClassPerfSummary {
            class_name: class.name().to_string(),
            single_candidate: summarize(&mut s_node),
            single_safe_reg: summarize(&mut s_reg),
            single_tier0_rx: summarize(&mut s_t0),
            single_tier1_rx: summarize(&mut s_t1),
            single_tier2_rx: summarize(&mut s_t2),
            single_immediate_return: summarize(&mut s_imm),
            single_skip_call: summarize(&mut s_skip),
            batch64_per_call_p50_ns: b_node_st.p50_ns / 64,
            safe_reg_batch64_per_call_p50_ns: b_reg_st.p50_ns / 64,
            tier0_rx_batch64_per_call_p50_ns: b_t0_st.p50_ns / 64,
            tier1_rx_batch64_per_call_p50_ns: b_t1_st.p50_ns / 64,
            tier2_rx_batch64_per_call_p50_ns: b_t2_st.p50_ns / 64,
            batch64_immediate_return_per_call_p50_ns: b_imm_st.p50_ns / 64,
            tier2_vs_safe_reg_permille,
            tier2_vs_safe_node_permille,
            tier2_vs_tier0_permille,
            batch64_candidate: b_node_st,
            batch64_safe_reg: b_reg_st,
            batch64_tier0_rx: b_t0_st,
            batch64_tier1_rx: b_t1_st,
            batch64_tier2_rx: b_t2_st,
            batch64_immediate_return: b_imm_st,
            batch64_skip_call: b_skip_st,
            abba_rounds: measured_rounds,
            checked_calls_per_batch: 64,
            check_failures: f_node,
            safe_reg_check_failures: f_reg,
            tier0_check_failures: f_t0,
            tier1_check_failures: f_t1,
            tier2_check_failures: f_t2,
        });
    }

    let ratio = |opp: u64, eq: u64| -> u64 { (opp.saturating_mul(1000)) / eq.max(1) };
    let opp_node = ratio(
        classes[1].batch64_candidate.p50_ns,
        classes[0].batch64_candidate.p50_ns,
    );
    let opp_reg = ratio(
        classes[1].batch64_safe_reg.p50_ns,
        classes[0].batch64_safe_reg.p50_ns,
    );
    let opp_t0 = ratio(
        classes[1].batch64_tier0_rx.p50_ns,
        classes[0].batch64_tier0_rx.p50_ns,
    );
    let opp_t1 = ratio(
        classes[1].batch64_tier1_rx.p50_ns,
        classes[0].batch64_tier1_rx.p50_ns,
    );
    let opp_t2 = ratio(
        classes[1].batch64_tier2_rx.p50_ns,
        classes[0].batch64_tier2_rx.p50_ns,
    );

    let no_opposite_sign_cliff = opp_node <= 1500;
    let all_tiers_no_opposite_sign_cliff =
        opp_node <= 1500 && opp_reg <= 1500 && opp_t0 <= 1500 && opp_t1 <= 1500 && opp_t2 <= 1500;

    let distinguishable_from_immediate_return = classes
        .iter()
        .all(|c| c.batch64_candidate.p50_ns > c.batch64_immediate_return.p50_ns);

    let release_below_memset_band = if cfg!(debug_assertions) {
        false
    } else {
        classes.iter().all(|c| c.batch64_per_call_p50_ns < 500)
    };

    // --- Task 07: Fused 64-Step Cut Head-to-Head A/B/B/A Benchmark (ONE RX call per 64-step cut) ---
    let ft0 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier0Portable)
        .expect("Fused Tier 0 W^X compile");
    let ft1 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt)
        .expect("Fused Tier 1 W^X compile");
    let ft2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)
        .expect("Fused Tier 2 W^X compile");

    let fused_tier0_sha256 = ft0.fused_cut.proof().sha256_hex.clone();
    let fused_tier1_sha256 = ft1.fused_cut.proof().sha256_hex.clone();
    let fused_tier2_sha256 = ft2.fused_cut.proof().sha256_hex.clone();
    let fused_rx_maps_transition = format!(
        "FT0:{}->{} FT1:{}->{} FT2:{}->{} (all_never_rwx={})",
        ft0.fused_cut.proof().perm_before,
        ft0.fused_cut.proof().perm_after,
        ft1.fused_cut.proof().perm_before,
        ft1.fused_cut.proof().perm_after,
        ft2.fused_cut.proof().perm_before,
        ft2.fused_cut.proof().perm_after,
        ft0.all_strict_wx() && ft1.all_strict_wx() && ft2.all_strict_wx()
    );

    let mut dn02_words64 = [0u64; 64];
    for (idx, slot) in dn02_words64.iter_mut().enumerate() {
        let mut w = (idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        w ^= w >> 29;
        *slot = w & 0x3FFF_FFFF_FFFF_FFFF;
    }
    let expected_dn02_batch64 = fused_dn02_batch_safe(&dn02_words64, 6).unwrap();

    let mut fused_classes = Vec::with_capacity(5);
    let mut fused_total_fail = 0u64;

    let fused_init = BlindRegPair::ZERO;
    let fused_inputs = InputClass::ALL.map(|class| {
        let mut ops64 = [0u8; 64];
        match class {
            InputClass::EqualPosPos => {
                let op = encode_reg_step_op(REG_STEP_POS, Q4Axis::E1) as u8;
                ops64.fill(op);
            }
            InputClass::OppositePosNeg => {
                let op_p = encode_reg_step_op(REG_STEP_POS, Q4Axis::E1) as u8;
                let op_n = encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1) as u8;
                for (i, slot) in ops64.iter_mut().enumerate() {
                    *slot = if i % 2 == 0 { op_p } else { op_n };
                }
            }
            InputClass::Hinge0H => {
                let op = encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1) as u8;
                ops64.fill(op);
            }
            InputClass::Dwell0D => {
                let op = encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1) as u8;
                ops64.fill(op);
            }
            InputClass::LiveDn02 => {}
        }

        let expected_fused_pair = step_fused_cut_safe(fused_init, &ops64, reg_adm).unwrap();

        (ops64, expected_fused_pair)
    });
    let mut fused = InputClass::ALL.map(|_| (samples(), [0u64; 5]));
    for (r, group) in class_rounds(warmup_rounds + measured_rounds) {
        let record = r >= warmup_rounds;
        for &class in group {
            let (ops64, expected_fused_pair) = fused_inputs[class as usize];
            let (cuts, failures) = &mut fused[class as usize];
            let [mut ff_node, mut ff_reg, mut ff_t0, mut ff_t1, mut ff_t2] = *failures;

            let run_safe_node_64 = |node: &mut BlindNode, tr: &mut CommitTrace| -> u64 {
                node.reset_in_place();
                tr.clear_in_place();
                match class {
                    InputClass::EqualPosPos => {
                        for _ in 0..64 {
                            let _ = node.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, tr);
                        }
                        u64::from(node.vertex.bits() == expected_fused_pair.vertex_bits())
                    }
                    InputClass::OppositePosNeg => {
                        for i in 0..64 {
                            let c = if i % 2 == 0 {
                                LocalContrast::Pos
                            } else {
                                LocalContrast::Neg
                            };
                            let _ = node.step_edge(&adm, Q4Axis::E1, c, tr);
                        }
                        u64::from(node.vertex.bits() == expected_fused_pair.vertex_bits())
                    }
                    InputClass::Hinge0H => {
                        for _ in 0..64 {
                            let _ = node.step_hinge(&adm, HingeZero, tr);
                        }
                        u64::from(node.vertex.bits() == expected_fused_pair.vertex_bits())
                    }
                    InputClass::Dwell0D => {
                        for _ in 0..64 {
                            let _ = node.step_dwell(&adm, DwellZero, tr);
                        }
                        u64::from(node.active_dwell_burst == 64 && tr.is_empty())
                    }
                    InputClass::LiveDn02 => {
                        let mut ok_all = true;
                        for _ in 0..64 {
                            let c6 = evaluate_window_clip_from_trace(&dn02_trace, 6, 18);
                            if !c6.conserved_3a {
                                ok_all = false;
                            }
                        }
                        u64::from(ok_all)
                    }
                }
            };

            let run_safe_reg_fused_64 = || -> u64 {
                if class == InputClass::LiveDn02 {
                    let got = fused_dn02_batch_safe(black_box(&dn02_words64), 6).unwrap_or(0);
                    u64::from(got == expected_dn02_batch64)
                } else {
                    let got = step_fused_cut_safe(black_box(fused_init), black_box(&ops64), reg_adm)
                        .unwrap_or(BlindRegPair::ZERO);
                    u64::from(got == expected_fused_pair)
                }
            };

            let run_tier_fused_64 = |bundle: &FusedTierKernelBundle| -> u64 {
                if class == InputClass::LiveDn02 {
                    let got = bundle
                        .fused_dn02_batch
                        .run_batch(black_box(&dn02_words64), 6)
                        .unwrap_or(0);
                    u64::from(got == expected_dn02_batch64)
                } else {
                    let got = bundle
                        .fused_cut
                        .run_cut(black_box(fused_init), black_box(&ops64), reg_adm)
                        .unwrap_or(BlindRegPair::ZERO);
                    u64::from(got == expected_fused_pair)
                }
            };

            // Phase A1: Safe Node + Safe Reg Fused
            let t = Instant::now();
            if black_box(run_safe_node_64(&mut preinit_node, &mut preinit_trace)) != 1 {
                ff_node += 1;
            }
            let d_node1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_safe_reg_fused_64()) != 1 {
                ff_reg += 1;
            }
            let d_reg1 = t.elapsed().as_nanos() as u64;

            // Phase B1: Tier 0 -> Tier 1 -> Tier 2 -> Controls
            let t = Instant::now();
            if black_box(run_tier_fused_64(&ft0)) != 1 {
                ff_t0 += 1;
            }
            let d_t0_1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_tier_fused_64(&ft1)) != 1 {
                ff_t1 += 1;
            }
            let d_t1_1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_tier_fused_64(&ft2)) != 1 {
                ff_t2 += 1;
            }
            let d_t2_1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(immediate_return_control(class)) != 1 {
                ff_node += 1;
            }
            let d_imm1 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            let _ = black_box(1u64);
            let d_skip1 = t.elapsed().as_nanos() as u64;

            // Phase B2: Reverse Controls -> Tier 2 -> Tier 1 -> Tier 0
            let t = Instant::now();
            let _ = black_box(1u64);
            let d_skip2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(immediate_return_control(class)) != 1 {
                ff_node += 1;
            }
            let d_imm2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_tier_fused_64(&ft2)) != 1 {
                ff_t2 += 1;
            }
            let d_t2_2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_tier_fused_64(&ft1)) != 1 {
                ff_t1 += 1;
            }
            let d_t1_2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_tier_fused_64(&ft0)) != 1 {
                ff_t0 += 1;
            }
            let d_t0_2 = t.elapsed().as_nanos() as u64;

            // Phase A2: Safe Reg Fused + Safe Node
            let t = Instant::now();
            if black_box(run_safe_reg_fused_64()) != 1 {
                ff_reg += 1;
            }
            let d_reg2 = t.elapsed().as_nanos() as u64;

            let t = Instant::now();
            if black_box(run_safe_node_64(&mut preinit_node, &mut preinit_trace)) != 1 {
                ff_node += 1;
            }
            let d_node2 = t.elapsed().as_nanos() as u64;

            *failures = [ff_node, ff_reg, ff_t0, ff_t1, ff_t2];
            if record {
                let [c_node, c_reg, c_t0, c_t1, c_t2, c_imm, c_skip] = cuts;
                c_node.extend_from_slice(&[d_node1, d_node2]);
                c_reg.extend_from_slice(&[d_reg1, d_reg2]);
                c_t0.extend_from_slice(&[d_t0_1, d_t0_2]);
                c_t1.extend_from_slice(&[d_t1_1, d_t1_2]);
                c_t2.extend_from_slice(&[d_t2_1, d_t2_2]);
                c_imm.extend_from_slice(&[d_imm1, d_imm2]);
                c_skip.extend_from_slice(&[d_skip1, d_skip2]);
            }
        }
    }
    for (class, (cuts, failures)) in InputClass::ALL.into_iter().zip(fused) {
        let [mut c_node, mut c_reg, mut c_t0, mut c_t1, mut c_t2, mut c_imm, mut c_skip] = cuts;
        let [ff_node, ff_reg, ff_t0, ff_t1, ff_t2] = failures;
        fused_total_fail += ff_node + ff_reg + ff_t0 + ff_t1 + ff_t2;

        let st_node = summarize(&mut c_node);
        let st_reg = summarize(&mut c_reg);
        let st_t0 = summarize(&mut c_t0);
        let st_t1 = summarize(&mut c_t1);
        let st_t2 = summarize(&mut c_t2);
        let st_imm = summarize(&mut c_imm);
        let st_skip = summarize(&mut c_skip);

        fused_classes.push(FusedClassPerfSummary {
            class_name: class.name().to_string(),
            steps_per_cut: 64,
            abba_rounds: measured_rounds,
            amortized_per_step_tenths_ns_safe_node: (st_node.p50_ns * 10) / 64,
            amortized_per_step_tenths_ns_safe_reg: (st_reg.p50_ns * 10) / 64,
            amortized_per_step_tenths_ns_tier0: (st_t0.p50_ns * 10) / 64,
            amortized_per_step_tenths_ns_tier1: (st_t1.p50_ns * 10) / 64,
            amortized_per_step_tenths_ns_tier2: (st_t2.p50_ns * 10) / 64,
            amortized_per_step_p50_ns_tier2: st_t2.p50_ns / 64,
            tier2_vs_safe_reg_permille: (st_t2.p50_ns.saturating_mul(1000)) / st_reg.p50_ns.max(1),
            tier2_vs_safe_node_permille: (st_t2.p50_ns.saturating_mul(1000)) / st_node.p50_ns.max(1),
            tier2_vs_tier0_permille: (st_t2.p50_ns.saturating_mul(1000)) / st_t0.p50_ns.max(1),
            cut_safe_node: st_node,
            cut_safe_reg_fused: st_reg,
            cut_tier0_fused_rx: st_t0,
            cut_tier1_fused_rx: st_t1,
            cut_tier2_fused_rx: st_t2,
            cut_immediate_return: st_imm,
            cut_skip_call: st_skip,
            check_failures_safe_node: ff_node,
            check_failures_safe_reg: ff_reg,
            check_failures_tier0: ff_t0,
            check_failures_tier1: ff_t1,
            check_failures_tier2: ff_t2,
        });
    }

    let f_opp_reg = ratio(
        fused_classes[1].cut_safe_reg_fused.p50_ns,
        fused_classes[0].cut_safe_reg_fused.p50_ns,
    );
    let f_opp_t0 = ratio(
        fused_classes[1].cut_tier0_fused_rx.p50_ns,
        fused_classes[0].cut_tier0_fused_rx.p50_ns,
    );
    let f_opp_t1 = ratio(
        fused_classes[1].cut_tier1_fused_rx.p50_ns,
        fused_classes[0].cut_tier1_fused_rx.p50_ns,
    );
    let f_opp_t2 = ratio(
        fused_classes[1].cut_tier2_fused_rx.p50_ns,
        fused_classes[0].cut_tier2_fused_rx.p50_ns,
    );
    let fused_all_tiers_no_opposite_sign_cliff =
        f_opp_reg <= 1500 && f_opp_t0 <= 1500 && f_opp_t1 <= 1500 && f_opp_t2 <= 1500;
    let fused_tier2_below_t06_ffi_floor = fused_classes
        .iter()
        .all(|fc| fc.amortized_per_step_p50_ns_tier2 < 17);
    let fused_tier2_le_tier0_on_dn02 =
        fused_classes[4].cut_tier2_fused_rx.p50_ns <= fused_classes[4].cut_tier0_fused_rx.p50_ns;

    // Live-measured RDTSCP /hw/tier0 closed-loop promotion & lag demotion
    let live_hw_loop = run_live_hw_tier0_closed_loop(HwCtlThresholds {
        promote_max_rho_d: 4,
        demote_min_rho_d: 12,
        min_confirm_beats: 2,
    })
    .expect("live RDTSCP /hw/tier0 closed loop must succeed");

    // Passive RAPL Q_ext delta probe over a real fused DN02 batch (V04 = 304)
    let rapl_delta = sample_rapl_delta_passive(|| {
        ft2.fused_dn02_batch.run_batch(&dn02_words64, 6).unwrap_or(0)
    });

    // G28 needs the full mask for both the baseline and the worker pair.
    drop(affinity);
    assert_eq!(allowed_cpus_in_process_mask(), cpus, "PERF-01 restore failed");

    // Task 08A pinned 1-core vs. 2-core aggregate fused-cut throughput scaling (F15(d))
    let multicore_scaling = run_t08a_multicore_scaling();

    // Task 08B elastic /between/mem (100k zero-malloc hot-cut + /proc/self/maps + VmRSS) & SSD /between/store
    let t08b_mem_store = run_t08b_mem_store_perf();

    Perf01Report {
        schema: "AO2_PERF01_T10_V1".to_string(),
        bundle_id: "BND-20261215-10".to_string(),
        build_profile,
        cpu_affinity_list,
        cpu_affinity_pinned_single_core,
        single_core_pin_cpu,
        methodology: "Fused 64-step cuts (ONE RX call per 64-step cut vs ONE Safe fused call) + per-step baseline across Safe BlindNode, Safe BlindRegPair, Tier 0 SWAR, Tier 1 POPCNT, Tier 2 BMI1/2 + live RDTSCP /hw/tier0 closed loop + passive RAPL Q_ext delta (V04=304) + natural-beat fixed-window async 1-core vs 2-core fused scaling (F15d) + elastic /between/mem (100k zero-malloc hot-cut + /proc/self/maps + VmRSS) & active slower-beat SSD /between/store".to_string(),
        order_schedule: "Unfused and fused class rounds equal_pos_pos/opposite_pos_neg/opposite_pos_neg/equal_pos_pos with mirrored engine and control order inside each round".to_string(),
        warmup_rounds,
        measured_rounds,
        hardcoded_cross_host_tick_ceiling: false,
        tier0_sha256,
        tier1_sha256,
        tier2_sha256,
        fused_tier0_sha256,
        fused_tier1_sha256,
        fused_tier2_sha256,
        rx_maps_transition,
        fused_rx_maps_transition,
        rapl_status_tag: rapl.status_tag().to_string(),
        rapl_errno: rapl.errno_code(),
        rapl_v04_passive_only: true,
        rapl_delta,
        live_hw_loop,
        multicore_scaling,
        classes,
        fused_classes,
        opposite_vs_equal_batch64_permille: opp_node,
        safe_reg_opposite_vs_equal_batch64_permille: opp_reg,
        tier0_opposite_vs_equal_batch64_permille: opp_t0,
        tier1_opposite_vs_equal_batch64_permille: opp_t1,
        tier2_opposite_vs_equal_batch64_permille: opp_t2,
        fused_safe_reg_opp_vs_eq_permille: f_opp_reg,
        fused_tier0_opp_vs_eq_permille: f_opp_t0,
        fused_tier1_opp_vs_eq_permille: f_opp_t1,
        fused_tier2_opp_vs_eq_permille: f_opp_t2,
        no_opposite_sign_cliff,
        all_tiers_no_opposite_sign_cliff,
        fused_all_tiers_no_opposite_sign_cliff,
        fused_all_tiers_zero_failures: fused_total_fail == 0,
        fused_tier2_below_t06_ffi_floor,
        fused_tier2_le_tier0_on_dn02,
        distinguishable_from_immediate_return,
        release_below_memset_band,
        all_checks_zero_failures: total_node_fail == 0,
        all_tiers_zero_failures: total_node_fail == 0
            && total_reg_fail == 0
            && total_t0_fail == 0
            && total_t1_fail == 0
            && total_t2_fail == 0,
        t08b_mem_store,
    }
}
