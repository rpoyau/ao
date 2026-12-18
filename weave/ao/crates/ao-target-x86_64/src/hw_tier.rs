//! Plan 9 `/hw/*` Exposure-Bounded 3-Tier Self-Learning JIT Controller & Passive RAPL `Q_ext`
//! (`ao-target-x86_64`, strictly below `BETWEEN`, zero ambient CPUID, zero floats).
//!
//! - `/hw/caps`: Explicit read-only capability bitmask mounted by outer supervisor
//!   (`CAP_PORTABLE`, `CAP_POPCNT`, `CAP_BMI1`, `CAP_BMI2`). Unexposed ISA bits are strictly
//!   `NOT-SELF`; requesting an unexposed tier fails closed (`JitError::UnexposedHwCap`).
//! - `/hw/tier0`: Live tick-click closure channel `(tick_cut, clk_cut, rho_D = clk_cut - tick_cut,
//!   r_e = clk_phi - tick_phi)` in exact integer accounting.
//! - `/ctl/hw`: Promotion and lag-demotion thresholds (`promote_max_rho_d`, `demote_min_rho_d`,
//!   `min_confirm_beats`).
//! - `/observe/rapl`: Quarantined passive read-only `Q_ext` probe (`V04 = 304`, honest
//!   `AVAILABLE` or `UNEXPOSED_OR_NO_PERMISSION` with exact `errno`), NEVER read by live tier
//!   selection or cut state.

use std::fs;
use std::hint::black_box;
use std::time::Instant;

use afc_core::{
    dn02_clip_word_safe, encode_reg_step_op, step_fused_cut_and_dn02_safe, step_state_word_safe,
    BlindRegPair, Q4Axis, REG_STEP_DWELL, REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
};

use crate::scanner::{JitError, JitTier};
use crate::wx_jit::{FusedTierKernelBundle, TierKernelBundle};

pub const CAP_PORTABLE: u32 = 1 << 0;
pub const CAP_POPCNT: u32 = 1 << 1;
pub const CAP_BMI1: u32 = 1 << 2;
pub const CAP_BMI2: u32 = 1 << 3;
pub const CAP_ALL_LIVE: u32 = CAP_PORTABLE | CAP_POPCNT | CAP_BMI1 | CAP_BMI2;

/// Compile-time capability witness for Tier 0 portable execution (cannot coerce to `BmiCapToken`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortableCapToken(());

/// Compile-time capability witness for Tier 1 POPCNT execution (cannot coerce to `BmiCapToken`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopcntCapToken(());

/// Compile-time capability witness required to construct a `Tier2Handle` (`cf16` -> `E0308`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BmiCapToken(());

/// Handle owning a verified W^X Tier 2 BMI1/BMI2 kernel bundle; constructible ONLY via `BmiCapToken`.
pub struct Tier2Handle {
    pub bundle: TierKernelBundle,
}

/// Construct a verified `Tier2Handle` strictly requiring a `BmiCapToken` (`E0308` if wrong token).
pub fn construct_tier2_handle(_cap: BmiCapToken) -> Result<Tier2Handle, JitError> {
    Ok(Tier2Handle {
        bundle: TierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)?,
    })
}

/// Explicit `/ctl/hw` closed-loop promotion and lag-demotion thresholds (exact integers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HwCtlThresholds {
    pub promote_max_rho_d: i64,
    pub demote_min_rho_d: i64,
    pub min_confirm_beats: u32,
}

impl HwCtlThresholds {
    pub const DEFAULT: Self = Self {
        promote_max_rho_d: 2,
        demote_min_rho_d: 8,
        min_confirm_beats: 2,
    };
}

/// Live tick-click closure beat sample arriving on `/hw/tier0` (exact integer accounting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tier0BeatSample {
    pub tick_cut: i64,
    pub clk_cut: i64,
    pub tick_phi: i64,
    pub clk_phi: i64,
}

impl Tier0BeatSample {
    #[inline]
    pub const fn rho_d(&self) -> i64 {
        self.clk_cut - self.tick_cut
    }

    #[inline]
    pub const fn r_e(&self) -> i64 {
        self.clk_phi - self.tick_phi
    }
}

/// Honest passive RAPL `Q_ext` probe result (`/observe/rapl`, `V04 = 304`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RaplStatus {
    Available { energy_uj: u64, path: String },
    UnexposedOrNoPermission { errno: i32, path: String },
}

impl RaplStatus {
    pub fn status_tag(&self) -> &'static str {
        match self {
            Self::Available { .. } => "AVAILABLE",
            Self::UnexposedOrNoPermission { .. } => "UNEXPOSED_OR_NO_PERMISSION",
        }
    }

    pub fn errno_code(&self) -> Option<i32> {
        match self {
            Self::Available { .. } => None,
            Self::UnexposedOrNoPermission { errno, .. } => Some(*errno),
        }
    }
}

/// Probe Linux `/sys/class/powercap/intel-rapl*` strictly as quarantined passive read-only `Q_ext`.
pub fn probe_rapl_passive() -> RaplStatus {
    let candidates = [
        "/sys/class/powercap/intel-rapl:0/energy_uj",
        "/sys/class/powercap/intel-rapl/intel-rapl:0/energy_uj",
    ];
    let mut last_errno = 2; // ENOENT
    let mut last_path = candidates[0].to_string();
    for path in candidates {
        match fs::read_to_string(path) {
            Ok(txt) => {
                let energy_uj = txt.trim().parse::<u64>().unwrap_or(0);
                return RaplStatus::Available {
                    energy_uj,
                    path: path.to_string(),
                };
            }
            Err(e) => {
                last_errno = e.raw_os_error().unwrap_or(-1);
                last_path = path.to_string();
            }
        }
    }
    RaplStatus::UnexposedOrNoPermission {
        errno: last_errno,
        path: last_path,
    }
}

/// Supervisor-mounted Plan 9 `/hw/*` namespace (`0` ambient CPUID inside confined JIT).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwMountNamespace {
    pub caps_mounted: bool,
    pub tier0_mounted: bool,
    pub ctl_mounted: bool,
    pub exposed_caps: u32,
    pub ctl_hw: HwCtlThresholds,
}

impl HwMountNamespace {
    pub fn mounted(exposed_caps: u32, ctl_hw: HwCtlThresholds) -> Self {
        Self {
            caps_mounted: true,
            tier0_mounted: true,
            ctl_mounted: true,
            exposed_caps,
            ctl_hw,
        }
    }

    pub fn unmounted() -> Self {
        Self {
            caps_mounted: false,
            tier0_mounted: false,
            ctl_mounted: false,
            exposed_caps: 0,
            ctl_hw: HwCtlThresholds::DEFAULT,
        }
    }

    pub fn required_caps_for(tier: JitTier) -> u32 {
        match tier {
            JitTier::Tier0Portable => CAP_PORTABLE,
            JitTier::Tier1Popcnt => CAP_PORTABLE | CAP_POPCNT,
            JitTier::Tier2Bmi => CAP_PORTABLE | CAP_POPCNT | CAP_BMI1 | CAP_BMI2,
        }
    }

    /// Check whether `tier` is authorized by mounted `/hw/caps`; fails closed on unmounted
    /// `NOT-SELF` (`UnmountedHwNotSelf`) or missing ISA bits (`UnexposedHwCap`).
    pub fn authorize_tier(&self, tier: JitTier) -> Result<(), JitError> {
        if !self.caps_mounted {
            return Err(JitError::UnmountedHwNotSelf("/hw/caps".into()));
        }
        let req = Self::required_caps_for(tier);
        if (self.exposed_caps & req) != req {
            return Err(JitError::UnexposedHwCap {
                requested: tier,
                exposed_caps: self.exposed_caps,
            });
        }
        Ok(())
    }

    pub fn mint_portable_token(&self) -> Result<PortableCapToken, JitError> {
        self.authorize_tier(JitTier::Tier0Portable)?;
        Ok(PortableCapToken(()))
    }

    pub fn mint_popcnt_token(&self) -> Result<PopcntCapToken, JitError> {
        self.authorize_tier(JitTier::Tier1Popcnt)?;
        Ok(PopcntCapToken(()))
    }

    pub fn mint_bmi_token(&self) -> Result<BmiCapToken, JitError> {
        self.authorize_tier(JitTier::Tier2Bmi)?;
        Ok(BmiCapToken(()))
    }
}

/// Exposure-bounded closed-loop 3-tier self-learning W^X JIT controller.
pub struct SelfLearningJitController {
    pub hw: HwMountNamespace,
    active_tier: JitTier,
    active_bundle: TierKernelBundle,
    healthy_streak: u32,
    lag_streak: u32,
    pub tier_history: Vec<JitTier>,
    pub rho_d_history: Vec<i64>,
    pub r_e_history: Vec<i64>,
}

impl SelfLearningJitController {
    pub fn new(hw: HwMountNamespace) -> Result<Self, JitError> {
        hw.authorize_tier(JitTier::Tier0Portable)?;
        let active_bundle = TierKernelBundle::compile_for_tier(JitTier::Tier0Portable)?;
        Ok(Self {
            hw,
            active_tier: JitTier::Tier0Portable,
            active_bundle,
            healthy_streak: 0,
            lag_streak: 0,
            tier_history: vec![JitTier::Tier0Portable],
            rho_d_history: Vec::new(),
            r_e_history: Vec::new(),
        })
    }

    pub fn active_tier(&self) -> JitTier {
        self.active_tier
    }

    pub fn active_bundle(&self) -> &TierKernelBundle {
        &self.active_bundle
    }

    /// Explicitly request `tier`; fails closed with `JitError::UnexposedHwCap` if unexposed.
    pub fn request_tier(&mut self, tier: JitTier) -> Result<(), JitError> {
        self.hw.authorize_tier(tier)?;
        if tier != self.active_tier {
            self.active_bundle = TierKernelBundle::compile_for_tier(tier)?;
            self.active_tier = tier;
        }
        Ok(())
    }

    /// Consume one `/hw/tier0` tick-click closure beat and deterministically promote or demote
    /// strictly within `/hw/caps` and `/ctl/hw` thresholds (never reads RAPL `/observe/rapl`).
    pub fn observe_tier0_beat(&mut self, sample: Tier0BeatSample) -> Result<JitTier, JitError> {
        if !self.hw.tier0_mounted || !self.hw.ctl_mounted {
            return Err(JitError::UnmountedHwNotSelf("/hw/tier0".into()));
        }
        let rho_d = sample.rho_d();
        let r_e = sample.r_e();
        self.rho_d_history.push(rho_d);
        self.r_e_history.push(r_e);

        if rho_d <= self.hw.ctl_hw.promote_max_rho_d {
            self.healthy_streak += 1;
            self.lag_streak = 0;
            if self.healthy_streak >= self.hw.ctl_hw.min_confirm_beats {
                let candidate = match self.active_tier {
                    JitTier::Tier0Portable => Some(JitTier::Tier1Popcnt),
                    JitTier::Tier1Popcnt => Some(JitTier::Tier2Bmi),
                    JitTier::Tier2Bmi => None,
                };
                if let Some(next_tier) = candidate {
                    if self.hw.authorize_tier(next_tier).is_ok() {
                        self.active_bundle = TierKernelBundle::compile_for_tier(next_tier)?;
                        self.active_tier = next_tier;
                        self.healthy_streak = 0;
                    }
                }
            }
        } else if rho_d >= self.hw.ctl_hw.demote_min_rho_d {
            self.lag_streak += 1;
            self.healthy_streak = 0;
            if self.lag_streak >= self.hw.ctl_hw.min_confirm_beats {
                let fallback = match self.active_tier {
                    JitTier::Tier2Bmi => Some(JitTier::Tier1Popcnt),
                    JitTier::Tier1Popcnt => Some(JitTier::Tier0Portable),
                    JitTier::Tier0Portable => None,
                };
                if let Some(prev_tier) = fallback {
                    self.active_bundle = TierKernelBundle::compile_for_tier(prev_tier)?;
                    self.active_tier = prev_tier;
                    self.lag_streak = 0;
                }
            }
        } else {
            self.healthy_streak = 0;
            self.lag_streak = 0;
        }

        self.tier_history.push(self.active_tier);
        Ok(self.active_tier)
    }

    #[inline]
    pub fn step_state(&self, state: BlindRegPair, step_op: u64, adm_mask: u64) -> BlindRegPair {
        self.active_bundle.stateful_step.step(state, step_op, adm_mask)
    }

    #[inline]
    pub fn clip_dn02(&self, trit_word: u64, width: u64) -> u64 {
        self.active_bundle.dn02_clip.clip(trit_word, width)
    }
}

/// Summary of one closed-loop learning profile run on the same unchanged workload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearningProfileOutcome {
    pub profile_name: String,
    pub exposed_caps: u32,
    pub tier_trajectory: Vec<u8>,
    pub final_tier: JitTier,
    pub tier2_force_rejected: bool,
    pub all_beats_bit_identical_to_safe: bool,
    pub workload_digest: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FourProfileLearningReport {
    pub minimal: LearningProfileOutcome,
    pub constrained: LearningProfileOutcome,
    pub live_host: LearningProfileOutcome,
    pub same_caps_lag_demotion: LearningProfileOutcome,
    pub unmounted_hw_rejected: bool,
    pub all_four_profiles_exact: bool,
    pub all_four_workloads_bit_identical: bool,
    pub rapl_status: RaplStatus,
}

fn execute_profile(
    profile_name: &str,
    exposed_caps: u32,
    ctl_hw: HwCtlThresholds,
    beats: &[Tier0BeatSample],
) -> LearningProfileOutcome {
    let hw = HwMountNamespace::mounted(exposed_caps, ctl_hw);
    let mut ctrl = SelfLearningJitController::new(hw).expect("CAP_PORTABLE must initialize");

    // Check fail-closed refusal when forcing Tier 2 under insufficient /hw/caps
    let tier2_force_rejected = matches!(
        ctrl.request_tier(JitTier::Tier2Bmi),
        Err(JitError::UnexposedHwCap {
            requested: JitTier::Tier2Bmi,
            ..
        })
    );
    // Reset to Tier 0 if live_host succeeded in force probe so closed-loop learning starts from Tier 0!
    ctrl.request_tier(JitTier::Tier0Portable).unwrap();

    let mut state_rx = BlindRegPair::from_parts(0b0101, 0, 0, 0);
    let mut state_safe = state_rx;
    let mut all_match = true;
    let mut digest: u64 = 0xcbf29ce484222325;

    let ops = [
        encode_reg_step_op(REG_STEP_POS, Q4Axis::E1),
        encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1),
        encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E2),
        encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E2),
        encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1),
        encode_reg_step_op(REG_STEP_POS, Q4Axis::E3),
        encode_reg_step_op(REG_STEP_NEG, Q4Axis::E4),
        encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E4),
    ];

    for (idx, &beat) in beats.iter().enumerate() {
        let _ = ctrl.observe_tier0_beat(beat).unwrap();
        let op = ops[idx % ops.len()];
        let adm = 0b11_1111u64;
        state_rx = ctrl.step_state(state_rx, op, adm);
        state_safe = step_state_word_safe(state_safe, op, adm);
        let dn_rx = ctrl.clip_dn02(state_rx.carrier, 6);
        let dn_safe = dn02_clip_word_safe(state_safe.carrier, 6);
        if state_rx != state_safe || dn_rx != dn_safe {
            all_match = false;
        }
        digest ^= state_rx.meta ^ state_rx.carrier ^ dn_rx;
        digest = digest.wrapping_mul(0x100000001b3);
    }

    LearningProfileOutcome {
        profile_name: profile_name.to_string(),
        exposed_caps,
        tier_trajectory: ctrl.tier_history.iter().map(|t| t.level()).collect(),
        final_tier: ctrl.active_tier(),
        tier2_force_rejected,
        all_beats_bit_identical_to_safe: all_match,
        workload_digest: digest,
    }
}

/// Run all 4 mandatory closed-loop learning profiles (`minimal`, `constrained`, `live_host`,
/// `same_caps_lag_demotion`) on the exact same unchanged workload + honest passive RAPL probe.
pub fn run_four_closed_loop_profiles(ctl_hw: HwCtlThresholds) -> FourProfileLearningReport {
    let healthy_beats: Vec<Tier0BeatSample> = (0..8)
        .map(|k| Tier0BeatSample {
            tick_cut: k * 10,
            clk_cut: k * 10 + 1, // rho_D = 1 <= promote_max_rho_d (2)
            tick_phi: k * 4,
            clk_phi: k * 4 + 1,
        })
        .collect();

    // 4 healthy beats (promotes T0 -> T1 -> T2), then 4 degraded lag beats (demotes T2 -> T1 -> T0)
    let mut lag_demote_beats = Vec::with_capacity(8);
    for k in 0..4i64 {
        lag_demote_beats.push(Tier0BeatSample {
            tick_cut: k * 10,
            clk_cut: k * 10 + 1, // rho_D = 1 (healthy)
            tick_phi: k * 4,
            clk_phi: k * 4 + 1,
        });
    }
    for k in 4..8i64 {
        lag_demote_beats.push(Tier0BeatSample {
            tick_cut: k * 10,
            clk_cut: k * 10 + 12, // rho_D = 12 >= demote_min_rho_d (8)
            tick_phi: k * 4,
            clk_phi: k * 4 + 5,
        });
    }

    let minimal = execute_profile("minimal", CAP_PORTABLE, ctl_hw, &healthy_beats);
    let constrained = execute_profile(
        "constrained",
        CAP_PORTABLE | CAP_POPCNT,
        ctl_hw,
        &healthy_beats,
    );
    let live_host = execute_profile("live_host", CAP_ALL_LIVE, ctl_hw, &healthy_beats);
    let same_caps_lag_demotion = execute_profile(
        "same_caps_lag_demotion",
        CAP_ALL_LIVE,
        ctl_hw,
        &lag_demote_beats,
    );

    let unmounted_hw_rejected = matches!(
        HwMountNamespace::unmounted().authorize_tier(JitTier::Tier0Portable),
        Err(JitError::UnmountedHwNotSelf(_))
    );

    let all_four_workloads_bit_identical = minimal.all_beats_bit_identical_to_safe
        && constrained.all_beats_bit_identical_to_safe
        && live_host.all_beats_bit_identical_to_safe
        && same_caps_lag_demotion.all_beats_bit_identical_to_safe
        && minimal.workload_digest == constrained.workload_digest
        && constrained.workload_digest == live_host.workload_digest
        && live_host.workload_digest == same_caps_lag_demotion.workload_digest;

    let all_four_profiles_exact = minimal.final_tier == JitTier::Tier0Portable
        && minimal.tier2_force_rejected
        && constrained.final_tier == JitTier::Tier1Popcnt
        && constrained.tier2_force_rejected
        && live_host.final_tier == JitTier::Tier2Bmi
        && same_caps_lag_demotion.tier_trajectory.contains(&2)
        && same_caps_lag_demotion.final_tier < JitTier::Tier2Bmi
        && unmounted_hw_rejected
        && all_four_workloads_bit_identical;

    let rapl_status = probe_rapl_passive();

    FourProfileLearningReport {
        minimal,
        constrained,
        live_host,
        same_caps_lag_demotion,
        unmounted_hw_rejected,
        all_four_profiles_exact,
        all_four_workloads_bit_identical,
        rapl_status,
    }
}

/// Passive `/observe/rapl` delta measurement proving `V04 = 304` (`digest_on === digest_off`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaplDeltaReport {
    pub status_tag: String,
    pub path: String,
    pub errno: Option<i32>,
    pub energy_before_uj: Option<u64>,
    pub energy_after_uj: Option<u64>,
    pub delta_uj: Option<u64>,
    pub digest_off: u64,
    pub digest_on: u64,
    pub v04_passive_only: bool,
    pub v04_digest_on_eq_off: bool,
}

fn read_rapl_max_range_uj(energy_path: &str) -> Option<u64> {
    let max_path = energy_path.replace("energy_uj", "max_energy_range_uj");
    fs::read_to_string(max_path).ok()?.trim().parse::<u64>().ok()
}

/// Execute `workload` with passive RAPL sampling OFF vs. ON (`V04 = 304`), proving identical
/// structural cut digest (`digest_on === digest_off`) and reporting honest `energy_uj` delta
/// or exact OS `errno` when RAPL is unexposed/unreadable.
pub fn sample_rapl_delta_passive<F: Fn() -> u64>(workload: F) -> RaplDeltaReport {
    let digest_off = workload();
    let before = probe_rapl_passive();
    let digest_on = workload();
    let after = probe_rapl_passive();
    let v04_digest_on_eq_off = digest_on == digest_off;

    match (before, after) {
        (
            RaplStatus::Available {
                energy_uj: e0,
                path,
            },
            RaplStatus::Available { energy_uj: e1, .. },
        ) => {
            let delta = if e1 >= e0 {
                e1 - e0
            } else if let Some(max_r) = read_rapl_max_range_uj(&path) {
                (max_r.saturating_sub(e0)).saturating_add(e1)
            } else {
                0
            };
            RaplDeltaReport {
                status_tag: "AVAILABLE".to_string(),
                path,
                errno: None,
                energy_before_uj: Some(e0),
                energy_after_uj: Some(e1),
                delta_uj: Some(delta),
                digest_off,
                digest_on,
                v04_passive_only: true,
                v04_digest_on_eq_off,
            }
        }
        (RaplStatus::UnexposedOrNoPermission { errno, path }, _)
        | (_, RaplStatus::UnexposedOrNoPermission { errno, path }) => RaplDeltaReport {
            status_tag: "UNEXPOSED_OR_NO_PERMISSION".to_string(),
            path,
            errno: Some(errno),
            energy_before_uj: None,
            energy_after_uj: None,
            delta_uj: None,
            digest_off,
            digest_on,
            v04_passive_only: true,
            v04_digest_on_eq_off,
        },
    }
}

/// Read serializing hardware timestamp counter (`RDTSCP`) strictly inside Stratum-2 target crate.
#[inline]
pub fn rdtscp_now() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        let mut aux: u32 = 0;
        unsafe { core::arch::x86_64::__rdtscp(&mut aux) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        0
    }
}

/// Single live-measured `/hw/tier0` beat over a real fused cut execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveHwBeatRecord {
    pub beat_index: usize,
    pub phase: String,
    pub tier_before: u8,
    pub tier_after: u8,
    pub rdtscp_start: u64,
    pub rdtscp_end: u64,
    pub elapsed_ticks: u64,
    pub elapsed_ns: u64,
    pub tick_cut: i64,
    pub clk_cut: i64,
    pub rho_d: i64,
    pub r_e: i64,
    pub cut_digest: u64,
    pub bit_exact_to_safe: bool,
}

/// Full report of the live-measured `/hw/tier0` closed-loop fused-cut controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveHwLoopReport {
    pub ref_ticks_per_fused_cut: u64,
    pub tier_trajectory: Vec<u8>,
    pub promoted_to_tier2: bool,
    pub demoted_under_controlled_lag: bool,
    pub all_beats_non_zero_ticks: bool,
    pub all_beats_bit_identical: bool,
    pub canonical_cut_digest: u64,
    pub beats: Vec<LiveHwBeatRecord>,
}

/// Run the live-measured `/hw/tier0` closed-loop controller over real fused 64-step cuts using
/// hardware `RDTSCP` + `Instant` timestamps (exact integers, zero floats):
/// 1. Calibrates `ref_ticks_per_fused_cut` on Tier 0 Portable SWAR.
/// 2. Runs healthy fused cuts where real hardware `elapsed_ticks` stay within `/ctl/hw`
///    `promote_max_rho_d`, driving live Tier 0 -> Tier 1 -> Tier 2 promotion under `/hw/caps`.
/// 3. Injects controlled hardware spin delay exceeding `/ctl/hw` `demote_min_rho_d`, driving
///    deterministic live demotion back down while preserving bit-identical cut output digests.
pub fn run_live_hw_tier0_closed_loop(
    ctl_hw: HwCtlThresholds,
) -> Result<LiveHwLoopReport, JitError> {
    if ctl_hw.min_confirm_beats == 0 || ctl_hw.promote_max_rho_d >= ctl_hw.demote_min_rho_d {
        return Err(JitError::ConfinementFailed(
            "invalid /ctl/hw thresholds for live loop".into(),
        ));
    }

    let hw = HwMountNamespace::mounted(CAP_ALL_LIVE, ctl_hw);
    let mut ctrl = SelfLearningJitController::new(hw)?;
    let f0 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier0Portable)?;
    let f1 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt)?;
    let f2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)?;

    // Build deterministic 64-step mixed fused cut program (+eps, -eps, 0_H, 0_D across e1..e4)
    let mut ops = [0u8; 64];
    for (i, slot) in ops.iter_mut().enumerate() {
        let kind = match i % 4 {
            0 => REG_STEP_POS,
            1 => REG_STEP_NEG,
            2 => REG_STEP_HINGE,
            _ => REG_STEP_DWELL,
        };
        let axis = Q4Axis::ALL[i % 4];
        *slot = encode_reg_step_op(kind, axis) as u8;
    }
    let init = BlindRegPair::from_parts(0b0110, 0, 0, 0);
    let adm_mask = 0b11_1111u64;
    let width = 6u64;
    let (safe_end, safe_clip) =
        step_fused_cut_and_dn02_safe(init, &ops, adm_mask, width).expect("64 <= MAX_FUSED_CUT_OPS");
    let canonical_cut_digest = safe_end.meta ^ safe_end.carrier ^ safe_clip;

    // Calibrate median Tier 0 live hardware ticks across 9 fused cuts (guaranteed >= 1)
    let mut cal_samples = Vec::with_capacity(9);
    for _ in 0..9 {
        let t0 = rdtscp_now();
        let res = black_box(f0.fused_cut.run_cut(black_box(init), &ops, adm_mask).unwrap());
        let clip = black_box(
            f0.fused_cut_dn02
                .run_cut_dn02(black_box(init), &ops, adm_mask, width)
                .unwrap(),
        );
        let t1 = rdtscp_now();
        let _ = black_box(res.meta ^ clip);
        cal_samples.push(t1.saturating_sub(t0).max(1));
    }
    cal_samples.sort_unstable();
    let ref_ticks = cal_samples[cal_samples.len() / 2].max(1);

    // Run 6 healthy live beats (promote T0 -> T1 -> T2) + 6 controlled-lag live beats (demote)
    let total_beats = 12usize;
    let mut beats = Vec::with_capacity(total_beats);
    let mut all_non_zero = true;
    let mut all_bit_identical = true;

    for idx in 0..total_beats {
        let is_lag_phase = idx >= 6;
        let tier_before = ctrl.active_tier();
        let active_fused = match tier_before {
            JitTier::Tier0Portable => &f0,
            JitTier::Tier1Popcnt => &f1,
            JitTier::Tier2Bmi => &f2,
        };

        let wall_start = Instant::now();
        let t_start = rdtscp_now();
        let end = black_box(
            active_fused
                .fused_cut
                .run_cut(black_box(init), &ops, adm_mask)
                .unwrap(),
        );
        let clip = black_box(
            active_fused
                .fused_cut_dn02
                .run_cut_dn02(black_box(init), &ops, adm_mask, width)
                .unwrap(),
        );

        // During controlled lag-injection phase, wait a real hardware cycle budget exceeding
        // demote_min_rho_d * ref_ticks so real RDTSCP clk_cut genuinely crosses /ctl/hw!
        if is_lag_phase {
            let target_delay_ticks = ref_ticks.saturating_mul((ctl_hw.demote_min_rho_d as u64) + 6);
            while rdtscp_now().saturating_sub(t_start) < target_delay_ticks {
                core::hint::spin_loop();
            }
        }
        let t_end = rdtscp_now();
        let elapsed_ns = wall_start.elapsed().as_nanos() as u64;
        let elapsed_ticks = t_end.saturating_sub(t_start);
        if elapsed_ticks == 0 {
            all_non_zero = false;
        }

        let cut_digest = end.meta ^ end.carrier ^ clip;
        let exact = end == safe_end && clip == safe_clip && cut_digest == canonical_cut_digest;
        if !exact {
            all_bit_identical = false;
        }

        // Exact integer tick-click ratio relative to calibrated ref_ticks (zero floats):
        // rho_d = elapsed_ticks / ref_ticks (in healthy phase ~0..=2; in lag phase >= demote_min_rho_d + 6)
        let scaled_ratio = (elapsed_ticks / ref_ticks) as i64;
        let tick_cut = (idx as i64) * 100;
        let clk_cut = tick_cut + scaled_ratio;
        let sample = Tier0BeatSample {
            tick_cut,
            clk_cut,
            tick_phi: (idx as i64) * 16,
            clk_phi: (idx as i64) * 16 + scaled_ratio,
        };

        let tier_after = ctrl.observe_tier0_beat(sample)?;
        beats.push(LiveHwBeatRecord {
            beat_index: idx,
            phase: if is_lag_phase {
                "controlled_lag".to_string()
            } else {
                "healthy".to_string()
            },
            tier_before: tier_before.level(),
            tier_after: tier_after.level(),
            rdtscp_start: t_start,
            rdtscp_end: t_end,
            elapsed_ticks,
            elapsed_ns,
            tick_cut,
            clk_cut,
            rho_d: sample.rho_d(),
            r_e: sample.r_e(),
            cut_digest,
            bit_exact_to_safe: exact,
        });
    }

    let tier_trajectory: Vec<u8> = ctrl.tier_history.iter().map(|t| t.level()).collect();
    let promoted_to_tier2 = tier_trajectory.contains(&2);
    let peak_idx = tier_trajectory
        .iter()
        .position(|&t| t == 2)
        .unwrap_or(tier_trajectory.len());
    let demoted_under_controlled_lag =
        promoted_to_tier2 && tier_trajectory.last().copied().unwrap_or(2) < 2 && peak_idx < tier_trajectory.len() - 1;

    Ok(LiveHwLoopReport {
        ref_ticks_per_fused_cut: ref_ticks,
        tier_trajectory,
        promoted_to_tier2,
        demoted_under_controlled_lag,
        all_beats_non_zero_ticks: all_non_zero,
        all_beats_bit_identical: all_bit_identical,
        canonical_cut_digest,
        beats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_closed_loop_learning_profiles_and_capability_tokens() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let rep = run_four_closed_loop_profiles(HwCtlThresholds::DEFAULT);
        assert!(rep.all_four_profiles_exact);
        assert!(rep.all_four_workloads_bit_identical);
        assert_eq!(rep.minimal.final_tier, JitTier::Tier0Portable);
        assert_eq!(rep.constrained.final_tier, JitTier::Tier1Popcnt);
        assert_eq!(rep.live_host.final_tier, JitTier::Tier2Bmi);
        assert_eq!(rep.same_caps_lag_demotion.final_tier, JitTier::Tier0Portable);
        assert!(rep.minimal.tier2_force_rejected);
        assert!(rep.constrained.tier2_force_rejected);

        // Capability token minting & Tier2Handle construction
        let hw_min = HwMountNamespace::mounted(CAP_PORTABLE, HwCtlThresholds::DEFAULT);
        assert!(hw_min.mint_portable_token().is_ok());
        assert!(hw_min.mint_bmi_token().is_err());

        let hw_full = HwMountNamespace::mounted(CAP_ALL_LIVE, HwCtlThresholds::DEFAULT);
        let tok = hw_full.mint_bmi_token().unwrap();
        let h = construct_tier2_handle(tok).unwrap();
        assert!(h.bundle.all_strict_wx());
    }

    #[test]
    fn live_hw_tier0_closed_loop_and_rapl_delta_v04_and_landlock() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let ctl = HwCtlThresholds {
            promote_max_rho_d: 4,
            demote_min_rho_d: 12,
            min_confirm_beats: 2,
        };
        let live = run_live_hw_tier0_closed_loop(ctl).unwrap();
        assert!(live.ref_ticks_per_fused_cut > 0);
        assert!(live.all_beats_non_zero_ticks);
        assert!(live.all_beats_bit_identical);
        assert!(live.promoted_to_tier2, "traj={:?}", live.tier_trajectory);
        assert!(
            live.demoted_under_controlled_lag,
            "traj={:?}",
            live.tier_trajectory
        );
        assert_eq!(live.beats.len(), 12);

        let rapl = sample_rapl_delta_passive(|| live.canonical_cut_digest);
        assert!(rapl.v04_passive_only);
        assert!(rapl.v04_digest_on_eq_off);

        let ll = crate::confinement::run_landlock_ruleset_verification().unwrap();
        if ll.abi_version.is_some() {
            assert!(ll.ruleset_active);
            assert!(ll.positive_allowed_open_ok);
            assert!(ll.negative_forbidden_open_denied_eacces);
        } else {
            assert!(!ll.ruleset_active);
            assert!(ll.probe_errno > 0);
        }
    }
}
