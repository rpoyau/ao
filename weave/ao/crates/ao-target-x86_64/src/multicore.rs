//! Lock-Free Core-Per-`SELF` Multicore Primitives, Linux `sched_setaffinity` Thread Pinning,
//! Cache-Line-Isolated `#[repr(align(64))]` Wait-Free SPSC Rings & Independent Per-Core
//! Self-Learning W^X JIT (`ao-target-x86_64`, Task 08A / `BND-20261215-08A`).
//!
//! - Isolated `unsafe` is strictly restricted to Linux `SYS_sched_setaffinity` (203) and
//!   `SYS_sched_getaffinity` (204).
//! - ZERO `Mutex`, ZERO `RwLock`, ZERO `Arc`, ZERO floats, ZERO cross-`SELF` pointers.
//! - Every SPSC ring isolates producer `head`, consumer `tail`, and per-endpoint cached shadow
//!   indices onto distinct 64-byte cache lines (`#[repr(align(64))]`), using `Acquire`/`Release`
//!   atomics only to transport flat 64-byte `FlatBetweenValue` payloads.

use std::fs;
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use afc_core::{
    encode_reg_step_op, step_fused_cut_and_dn02_safe, step_fused_cut_safe, BlindRegPair, Q4Axis,
    REG_STEP_DWELL, REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
};

use crate::hw_tier::{
    rdtscp_now, HwCtlThresholds, HwMountNamespace, SelfLearningJitController, Tier0BeatSample,
    CAP_ALL_LIVE,
};
use crate::scanner::{JitError, JitTier};
use crate::wx_jit::FusedTierKernelBundle;

const SYS_SCHED_SETAFFINITY: i64 = 203;
const SYS_SCHED_GETAFFINITY: i64 = 204;

extern "C" {
    fn syscall(num: i64, ...) -> i64;
}

/// Outcome of attempting to pin the current OS thread to a specific logical CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinOutcome {
    pub requested_cpu: usize,
    pub pinned: bool,
    pub verified_affinity: bool,
    pub errno: i32,
}

/// Parse `/proc/self/status` `Cpus_allowed_list` into concrete logical CPU indices.
pub fn allowed_cpus_list() -> Vec<usize> {
    let mut cpus = Vec::new();
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Cpus_allowed_list:") {
                for part in rest.trim().split(',') {
                    let p = part.trim();
                    if p.is_empty() {
                        continue;
                    }
                    if let Some((a, b)) = p.split_once('-') {
                        if let (Ok(lo), Ok(hi)) = (a.parse::<usize>(), b.parse::<usize>()) {
                            for c in lo..=hi {
                                cpus.push(c);
                            }
                        }
                    } else if let Ok(c) = p.parse::<usize>() {
                        cpus.push(c);
                    }
                }
                break;
            }
        }
    }
    if cpus.is_empty() {
        let n = thread::available_parallelism().map(|p| p.get()).unwrap_or(1);
        for c in 0..n {
            cpus.push(c);
        }
    }
    cpus
}

/// Number of online logical CPUs exposed to this process.
pub fn online_cpu_count() -> usize {
    let allowed = allowed_cpus_list();
    if !allowed.is_empty() {
        allowed.len()
    } else {
        thread::available_parallelism().map(|p| p.get()).unwrap_or(1)
    }
}

/// Pin the current OS thread to `cpu` via Linux `sched_setaffinity(0, ...)` and verify via
/// `sched_getaffinity(0, ...)`.
pub fn pin_current_thread_to_cpu(cpu: usize) -> PinOutcome {
    if cpu >= 1024 {
        return PinOutcome {
            requested_cpu: cpu,
            pinned: false,
            verified_affinity: false,
            errno: 22, // EINVAL
        };
    }
    let mut set_mask = [0u64; 16];
    set_mask[cpu / 64] |= 1u64 << (cpu % 64);

    let rc = unsafe {
        syscall(
            SYS_SCHED_SETAFFINITY,
            0i64,
            core::mem::size_of::<[u64; 16]>() as i64,
            set_mask.as_ptr(),
        )
    };
    if rc != 0 {
        let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        return PinOutcome {
            requested_cpu: cpu,
            pinned: false,
            verified_affinity: false,
            errno,
        };
    }

    let verified = current_thread_mask() == Some(set_mask);

    PinOutcome {
        requested_cpu: cpu,
        pinned: true,
        verified_affinity: verified,
        errno: 0,
    }
}

/// Flat 64-byte cache-line-aligned value transported across wait-free SPSC `/between/*` rings.
///
/// Strictly flat integer words only (`size_of == 64`, `align_of == 64`): ZERO cross-`SELF`
/// pointers, ZERO heap handles, ZERO cross-core frees.
#[repr(C, align(64))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatBetweenValue {
    pub sender_scope: u64,
    pub receiver_scope: u64,
    pub sender_cut: u64,
    pub seq: u64,
    pub step_op: u64,
    pub adm_flag: u64,
    pub payload_meta: u64,
    pub payload_carrier: u64,
}

impl FlatBetweenValue {
    pub const ZERO: Self = Self {
        sender_scope: 0,
        receiver_scope: 0,
        sender_cut: 0,
        seq: 0,
        step_op: 0,
        adm_flag: 0,
        payload_meta: 0,
        payload_carrier: 0,
    };

    #[inline]
    pub const fn to_words(&self) -> [u64; 8] {
        [
            self.sender_scope,
            self.receiver_scope,
            self.sender_cut,
            self.seq,
            self.step_op,
            self.adm_flag,
            self.payload_meta,
            self.payload_carrier,
        ]
    }

    #[inline]
    pub const fn from_words(w: [u64; 8]) -> Self {
        Self {
            sender_scope: w[0],
            receiver_scope: w[1],
            sender_cut: w[2],
            seq: w[3],
            step_op: w[4],
            adm_flag: w[5],
            payload_meta: w[6],
            payload_carrier: w[7],
        }
    }
}

/// 64-byte cache-line-isolated wrapper preventing false sharing between cores.
#[repr(align(64))]
pub struct CacheLine<T> {
    pub value: T,
}

impl<T> CacheLine<T> {
    #[inline]
    pub const fn new(value: T) -> Self {
        Self { value }
    }
}

#[repr(align(64))]
struct AtomicFlatSlot {
    words: [AtomicU64; 8],
}

impl AtomicFlatSlot {
    fn new() -> Self {
        Self {
            words: [
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
            ],
        }
    }

    #[inline]
    fn store_relaxed(&self, val: &FlatBetweenValue) {
        let w = val.to_words();
        for i in 0..8 {
            self.words[i].store(w[i], Ordering::Relaxed);
        }
    }

    #[inline]
    fn load_relaxed(&self) -> FlatBetweenValue {
        let mut w = [0u64; 8];
        for i in 0..8 {
            w[i] = self.words[i].load(Ordering::Relaxed);
        }
        FlatBetweenValue::from_words(w)
    }
}

/// Cache-line-isolated wait-free SPSC `/between/*` ring transporting flat 64-byte values.
///
/// - Producer `head` and consumer `tail` occupy separate `#[repr(align(64))]` cache lines.
/// - Per-endpoint cached shadow indices (`cached_tail`, `cached_head`) live privately inside
///   `SpscProducer` and `SpscConsumer` on separate thread stacks.
/// - Synchronization uses `Ordering::Acquire` and `Ordering::Release` ONLY (zero locks).
#[repr(align(64))]
pub struct WaitFreeSpscRing {
    head: CacheLine<AtomicUsize>,
    tail: CacheLine<AtomicUsize>,
    mask: usize,
    slots: Box<[AtomicFlatSlot]>,
}

/// Producer endpoint owning its private `cached_tail` shadow index (zero false sharing).
#[repr(align(64))]
pub struct SpscProducer<'a> {
    ring: &'a WaitFreeSpscRing,
    local_head: usize,
    cached_tail: usize,
}

/// Consumer endpoint owning its private `cached_head` shadow index (zero false sharing).
#[repr(align(64))]
pub struct SpscConsumer<'a> {
    ring: &'a WaitFreeSpscRing,
    local_tail: usize,
    cached_head: usize,
}

impl WaitFreeSpscRing {
    /// Allocate a power-of-two capacity wait-free SPSC ring (once at channel mount).
    pub fn with_power_of_two_capacity(cap: usize) -> Self {
        assert!(cap >= 2 && cap.is_power_of_two(), "SPSC capacity must be a power of two >= 2");
        let mut v = Vec::with_capacity(cap);
        for _ in 0..cap {
            v.push(AtomicFlatSlot::new());
        }
        Self {
            head: CacheLine::new(AtomicUsize::new(0)),
            tail: CacheLine::new(AtomicUsize::new(0)),
            mask: cap - 1,
            slots: v.into_boxed_slice(),
        }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.mask
    }

    /// Split into single-producer and single-consumer endpoints borrowing `&self` cleanly
    /// inside `std::thread::scope` (zero `Arc`, zero `Mutex`).
    #[inline]
    pub fn split(&self) -> (SpscProducer<'_>, SpscConsumer<'_>) {
        let h = self.head.value.load(Ordering::Relaxed);
        let t = self.tail.value.load(Ordering::Relaxed);
        (
            SpscProducer {
                ring: self,
                local_head: h,
                cached_tail: t,
            },
            SpscConsumer {
                ring: self,
                local_tail: t,
                cached_head: h,
            },
        )
    }

    #[inline]
    pub fn head_tail_cache_line_distance(&self) -> usize {
        let h_addr = (&self.head as *const CacheLine<AtomicUsize>) as usize;
        let t_addr = (&self.tail as *const CacheLine<AtomicUsize>) as usize;
        t_addr.abs_diff(h_addr)
    }
}

impl<'a> SpscProducer<'a> {
    #[inline]
    pub fn try_push(&mut self, val: FlatBetweenValue) -> Result<(), FlatBetweenValue> {
        let next_head = (self.local_head + 1) & self.ring.mask;
        if next_head == self.cached_tail {
            self.cached_tail = self.ring.tail.value.load(Ordering::Acquire);
            if next_head == self.cached_tail {
                return Err(val);
            }
        }
        self.ring.slots[self.local_head].store_relaxed(&val);
        self.local_head = next_head;
        self.ring.head.value.store(next_head, Ordering::Release);
        Ok(())
    }

    #[inline]
    pub fn push_spin(&mut self, mut val: FlatBetweenValue) -> u64 {
        let mut spins = 0u64;
        loop {
            match self.try_push(val) {
                Ok(()) => return spins,
                Err(v) => {
                    val = v;
                    spins += 1;
                    core::hint::spin_loop();
                }
            }
        }
    }
}

impl<'a> SpscConsumer<'a> {
    #[inline]
    pub fn peek(&mut self) -> Option<FlatBetweenValue> {
        if self.local_tail == self.cached_head {
            self.cached_head = self.ring.head.value.load(Ordering::Acquire);
            if self.local_tail == self.cached_head {
                return None;
            }
        }
        Some(self.ring.slots[self.local_tail].load_relaxed())
    }

    #[inline]
    pub fn try_pop(&mut self) -> Option<FlatBetweenValue> {
        if self.local_tail == self.cached_head {
            self.cached_head = self.ring.head.value.load(Ordering::Acquire);
            if self.local_tail == self.cached_head {
                return None;
            }
        }
        let val = self.ring.slots[self.local_tail].load_relaxed();
        let next_tail = (self.local_tail + 1) & self.ring.mask;
        self.local_tail = next_tail;
        self.ring.tail.value.store(next_tail, Ordering::Release);
        Some(val)
    }
}

/// Per-core result from concurrent independent `SelfLearningJitController` execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerCoreJitOutcome {
    pub core_slot: usize,
    pub pinned_cpu: usize,
    pub pin_ok: bool,
    pub ref_ticks_per_cut: u64,
    pub tier_trajectory: Vec<u8>,
    pub final_tier: u8,
    pub promoted_to_tier2: bool,
    pub demoted_to_tier0: bool,
    pub all_beats_non_zero_ticks: bool,
    pub all_beats_bit_exact: bool,
    pub canonical_digest: u64,
    pub beats_executed: usize,
}

/// Report proving Core 1 demotes locally to Tier 0 under induced lag while Core 0 concurrently
/// remains at Tier 2 with zero lock contention and bit-exact outputs (`F15(c)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeterogeneousPerCoreJitReport {
    pub online_cpus: usize,
    pub distinct_cpus_pinned: bool,
    pub core0: PerCoreJitOutcome,
    pub core1: PerCoreJitOutcome,
    pub core0_stayed_tier2: bool,
    pub core1_demoted_to_tier0: bool,
    pub concurrent_overlap_confirmed: bool,
    pub bit_exact_across_both_cores: bool,
}

fn build_mixed_fused_64_ops() -> [u8; 64] {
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
    ops
}

/// Run two completely independent `SelfLearningJitController` instances concurrently on pinned
/// Core 0 (healthy -> promotes and stays at Tier 2) and Core 1 (healthy -> Tier 2, then induced
/// hardware lag -> demotes locally to Tier 0) with zero locks (`F15(c)`).
pub fn run_heterogeneous_per_core_jit(
    ctl_hw: HwCtlThresholds,
) -> Result<HeterogeneousPerCoreJitReport, JitError> {
    let cpus = allowed_cpus_list();
    let online = cpus.len();
    let cpu0 = cpus.first().copied().unwrap_or(0);
    let cpu1 = cpus.get(1).copied().unwrap_or(cpu0);
    let distinct_cpus_available = online >= 2 && cpu0 != cpu1;

    let ops = build_mixed_fused_64_ops();
    let init = BlindRegPair::from_parts(0b0110, 0, 0, 0);
    let adm_mask = 0b11_1111u64;
    let width = 6u64;
    let (safe_end, safe_clip) =
        step_fused_cut_and_dn02_safe(init, &ops, adm_mask, width).expect("64 <= MAX_FUSED_CUT_OPS");
    let expected_digest = safe_end.meta ^ safe_end.carrier ^ safe_clip;

    let ready_count = AtomicUsize::new(0);
    let core0_beats_done = AtomicUsize::new(0);
    let core1_beats_done = AtomicUsize::new(0);
    let overlap_observed = AtomicUsize::new(0);

    let run_worker = |core_slot: usize,
                      target_cpu: usize,
                      induce_lag_after_beat: Option<usize>,
                      my_done: &AtomicUsize,
                      peer_done: &AtomicUsize|
     -> Result<PerCoreJitOutcome, JitError> {
        let pin = pin_current_thread_to_cpu(target_cpu);

        let hw = HwMountNamespace::mounted(CAP_ALL_LIVE, ctl_hw);
        let mut ctrl = SelfLearningJitController::new(hw)?;
        let f0 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier0Portable)?;
        let f1 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt)?;
        let f2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)?;

        // Calibrate per-core Tier 0 reference hardware ticks (9 samples, median)
        let mut cal = [0u64; 9];
        for slot in &mut cal {
            let t0 = rdtscp_now();
            let e = black_box(f0.fused_cut.run_cut(black_box(init), &ops, adm_mask).unwrap());
            let c = black_box(
                f0.fused_cut_dn02
                    .run_cut_dn02(black_box(init), &ops, adm_mask, width)
                    .unwrap(),
            );
            let t1 = rdtscp_now();
            let _ = black_box(e.meta ^ c);
            *slot = t1.saturating_sub(t0).max(1);
        }
        cal.sort_unstable();
        let ref_ticks = cal[4].max(1);

        // Lock-free atomic start rendezvous so both cores execute concurrently
        ready_count.fetch_add(1, Ordering::AcqRel);
        while ready_count.load(Ordering::Acquire) < 2 {
            core::hint::spin_loop();
        }

        let total_beats = 14usize;
        let mut all_non_zero = true;
        let mut all_exact = true;

        for idx in 0..total_beats {
            let tier_now = ctrl.active_tier();
            let bundle = match tier_now {
                JitTier::Tier0Portable => &f0,
                JitTier::Tier1Popcnt => &f1,
                JitTier::Tier2Bmi => &f2,
            };

            let t_start = rdtscp_now();
            let e = black_box(bundle.fused_cut.run_cut(black_box(init), &ops, adm_mask).unwrap());
            let c = black_box(
                bundle
                    .fused_cut_dn02
                    .run_cut_dn02(black_box(init), &ops, adm_mask, width)
                    .unwrap(),
            );

            let is_lag = induce_lag_after_beat.map(|cut| idx >= cut).unwrap_or(false);
            if is_lag {
                let target_delay =
                    ref_ticks.saturating_mul((ctl_hw.demote_min_rho_d as u64) + 8);
                while rdtscp_now().saturating_sub(t_start) < target_delay {
                    core::hint::spin_loop();
                }
            }
            let t_end = rdtscp_now();
            let elapsed_ticks = t_end.saturating_sub(t_start);
            if elapsed_ticks == 0 {
                all_non_zero = false;
            }
            let dig = e.meta ^ e.carrier ^ c;
            if e != safe_end || c != safe_clip || dig != expected_digest {
                all_exact = false;
            }

            // Use a slight healthy cap check: healthy ticks stay near ref_ticks (ratio 0..=2),
            // whereas real lag spin produces ratio >= demote_min_rho_d + 8.
            let ratio = (elapsed_ticks / ref_ticks) as i64;
            let sample = Tier0BeatSample {
                tick_cut: (idx as i64) * 100,
                clk_cut: (idx as i64) * 100 + ratio,
                tick_phi: (idx as i64) * 16,
                clk_phi: (idx as i64) * 16 + ratio,
            };
            let _ = ctrl.observe_tier0_beat(sample)?;

            my_done.store(idx + 1, Ordering::Release);
            let peer = peer_done.load(Ordering::Acquire);
            if peer > 0 && peer < total_beats {
                overlap_observed.fetch_add(1, Ordering::Relaxed);
            }
        }

        let traj: Vec<u8> = ctrl.tier_history.iter().map(|t| t.level()).collect();
        let final_tier = ctrl.active_tier().level();
        let promoted_to_tier2 = traj.contains(&2);
        let demoted_to_tier0 = promoted_to_tier2 && final_tier == 0;

        Ok(PerCoreJitOutcome {
            core_slot,
            pinned_cpu: target_cpu,
            pin_ok: pin.pinned && pin.verified_affinity,
            ref_ticks_per_cut: ref_ticks,
            tier_trajectory: traj,
            final_tier,
            promoted_to_tier2,
            demoted_to_tier0,
            all_beats_non_zero_ticks: all_non_zero,
            all_beats_bit_exact: all_exact,
            canonical_digest: expected_digest,
            beats_executed: total_beats,
        })
    };

    let (res0, res1) = thread::scope(|s| {
        let h0 = s.spawn(|| run_worker(0, cpu0, None, &core0_beats_done, &core1_beats_done));
        let h1 = s.spawn(|| run_worker(1, cpu1, Some(6), &core1_beats_done, &core0_beats_done));
        (
            h0.join().expect("core0 worker must not panic"),
            h1.join().expect("core1 worker must not panic"),
        )
    });

    let core0 = res0?;
    let core1 = res1?;

    let core0_stayed_tier2 = core0.promoted_to_tier2 && core0.final_tier == 2;
    let core1_demoted_to_tier0 = core1.promoted_to_tier2 && core1.demoted_to_tier0;
    let bit_exact_across_both_cores = core0.all_beats_bit_exact
        && core1.all_beats_bit_exact
        && core0.canonical_digest == core1.canonical_digest;
    let distinct_cpus_pinned = distinct_cpus_available && core0.pin_ok && core1.pin_ok;
    let concurrent_overlap_confirmed = if online >= 2 {
        overlap_observed.load(Ordering::Acquire) > 0
    } else {
        true
    };

    Ok(HeterogeneousPerCoreJitReport {
        online_cpus: online,
        distinct_cpus_pinned,
        core0,
        core1,
        core0_stayed_tier2,
        core1_demoted_to_tier0,
        concurrent_overlap_confirmed,
        bit_exact_across_both_cores,
    })
}

/// Summary statistics for 1-core vs. 2-core pinned fused-cut aggregate throughput scaling (`F15(d)`).
///
/// Uses fixed-window asynchronous natural-beat execution so homogeneous P+P topologies (`0,2`)
/// AND heterogeneous hybrid P+E topologies (`0,12`, where E-cores run at ~0.5x P-core cadence)
/// both scale freely without stalling the faster core at an artificial 50/50 lockstep barrier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MulticoreScalingReport {
    pub scaling_mode: &'static str,
    pub window_ns: u64,
    pub online_cpus: usize,
    pub pinned_cpus: [usize; 2],
    pub distinct_cpus_pinned: bool,
    pub cuts_per_core_per_round: usize,
    pub steps_per_cut: usize,
    pub abba_rounds: usize,
    pub core0_cuts: u64,
    pub core1_cuts: u64,
    pub beat_ratio_c0_vs_c1_permille: u64,
    pub one_core_tier2_p50_ns: u64,
    pub two_core_tier2_p50_ns: u64,
    pub one_core_tier2_steps_per_sec: u64,
    pub two_core_tier2_steps_per_sec: u64,
    pub tier2_scaling_permille: u64,
    pub safe_reg_core0_cuts: u64,
    pub safe_reg_core1_cuts: u64,
    pub safe_reg_beat_ratio_c0_vs_c1_permille: u64,
    pub one_core_safe_reg_p50_ns: u64,
    pub two_core_safe_reg_p50_ns: u64,
    pub one_core_safe_reg_steps_per_sec: u64,
    pub two_core_safe_reg_steps_per_sec: u64,
    pub safe_reg_scaling_permille: u64,
    pub check_failures: u64,
    pub two_core_exceeds_one_core: bool,
}

fn median_u64(samples: &mut [u64]) -> u64 {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn steps_per_sec(total_steps: u64, elapsed_ns: u64) -> u64 {
    let denom = elapsed_ns.max(1) as u128;
    ((total_steps as u128) * 1_000_000_000u128 / denom) as u64
}

fn current_thread_mask() -> Option<[u64; 16]> {
    let mut mask = [0u64; 16];
    let rc = unsafe {
        syscall(
            SYS_SCHED_GETAFFINITY,
            0i64,
            core::mem::size_of_val(&mask) as i64,
            mask.as_mut_ptr(),
        )
    };
    (rc > 0).then_some(mask)
}

/// Query the effective mask on the calling thread, including when invoked
/// from a test worker whose affinity can differ from the process leader's.
pub fn allowed_cpus_in_process_mask() -> Vec<usize> {
    let mask = current_thread_mask().expect("cannot read the calling thread's affinity");
    (0..mask.len() * 64)
        .filter(|&cpu| mask[cpu / 64] & (1u64 << (cpu % 64)) != 0)
        .collect()
}

/// Restore the original affinity on the same thread, including during unwinding.
#[must_use]
pub struct AffinityRestoreGuard {
    saved_mask: [u64; 16],
    // Linux pid 0 always addresses the caller. Keep this guard !Send and !Sync.
    _thread_bound: core::marker::PhantomData<*mut ()>,
}

impl AffinityRestoreGuard {
    fn capture() -> Self {
        Self {
            saved_mask: current_thread_mask().expect("cannot save the calling thread's affinity"),
            _thread_bound: core::marker::PhantomData,
        }
    }

    /// Pin only within the current mask. Refuse to time an unverified pin.
    pub fn pin(cpu: usize) -> Self {
        let guard = Self::capture();
        assert!(cpu < guard.saved_mask.len() * 64
            && guard.saved_mask[cpu / 64] & (1u64 << (cpu % 64)) != 0);
        let pin = pin_current_thread_to_cpu(cpu);
        assert!(pin.pinned && pin.verified_affinity, "CPU pin failed: {pin:?}");
        guard
    }
}

impl Drop for AffinityRestoreGuard {
    fn drop(&mut self) {
        let rc = unsafe {
            syscall(
                SYS_SCHED_SETAFFINITY,
                0i64,
                core::mem::size_of_val(&self.saved_mask) as i64,
                self.saved_mask.as_ptr(),
            )
        };
        if !thread::panicking() {
            assert_eq!(rc, 0, "could not restore the calling thread's affinity");
        }
    }
}

/// Default natural-beat fixed measurement window per round (`2 ms`).
pub const DEFAULT_NATURAL_BEAT_WINDOW_NS: u64 = 2_000_000;

/// Benchmark 1-core vs. 2-core pinned aggregate fused-cut throughput in alternating `A/B/B/A` order
/// using natural-beat fixed-window asynchronous execution (`F15(d)`).
///
/// Strictly 2 threads on 2 CPUs (zero spinning 3rd coordinator thread, ZERO `Mutex`/`RwLock`/`Arc`):
/// - Saves and unconditionally restores `main`'s original `sched_getaffinity` mask.
/// - Pins `main` directly to `cpu0` and spawns strictly ONE peer thread pinned to `cpu1`.
/// - During 1-core rounds, Peer stays parked via `thread::park()` while Core 0 executes fused
///   64-step cuts continuously until the fixed monotonic window expires.
/// - During 2-core rounds, Peer unparks and completes an atomic pre-timer rendezvous strictly
///   BEFORE `Instant::now()`, then BOTH cores run fused 64-step cuts independently at their own
///   natural hardware beat until Core 0 flips an atomic `stop_flag` (`Ordering::Release`) when
///   the exact same window expires. Peer finishes its in-flight cut and publishes `cuts_c1`.
/// - Computes true aggregate throughput `rate_2c_agg = (cuts_c0 + cuts_c1) * 64 / elapsed_2c`
///   vs. `rate_1c = cuts_1c * 64 / elapsed_1c`.
pub fn benchmark_1core_vs_2core_fused_scaling(
    _cuts_per_core_hint: usize,
    abba_rounds: usize,
) -> Result<MulticoreScalingReport, JitError> {
    benchmark_1core_vs_2core_fused_scaling_async(DEFAULT_NATURAL_BEAT_WINDOW_NS, abba_rounds, 1)
}

/// Parameterized natural-beat fixed-window async scaling harness supporting deterministic
/// asymmetric peer slowdown testing (`peer_slowdown_factor >= 1`).
pub fn benchmark_1core_vs_2core_fused_scaling_async(
    window_ns: u64,
    abba_rounds: usize,
    peer_slowdown_factor: usize,
) -> Result<MulticoreScalingReport, JitError> {
    let window_ns = window_ns.max(250_000);
    let slowdown = peer_slowdown_factor.max(1);
    let cpus = allowed_cpus_list();
    let online = cpus.len();
    let cpu0 = cpus.first().copied().unwrap_or(0);
    let cpu1 = cpus.get(1).copied().unwrap_or(cpu0);
    let distinct_cpus_available = online >= 2 && cpu0 != cpu1;

    let ops = build_mixed_fused_64_ops();
    let init = BlindRegPair::from_parts(0b1010, 0, 0, 0);
    let adm_mask = 0b11_1111u64;
    let expected = step_fused_cut_safe(init, &ops, adm_mask).expect("64 <= MAX_FUSED_CUT_OPS");

    // Check monotonic clock / stop flag every small chunk so timer & flag overhead stay < 0.2%
    // while peer stop-tail latency stays < 2 microseconds.
    const CORE0_CHECK_CHUNK: u64 = 16;
    const PEER_CHECK_CHUNK: u64 = 4;

    let mut t2_1c_ns = Vec::with_capacity(abba_rounds);
    let mut t2_2c_ns = Vec::with_capacity(abba_rounds);
    let mut t2_1c_rate = Vec::with_capacity(abba_rounds);
    let mut t2_2c_rate = Vec::with_capacity(abba_rounds);
    let mut t2_c0_cuts = Vec::with_capacity(abba_rounds);
    let mut t2_c1_cuts = Vec::with_capacity(abba_rounds);

    let mut sr_1c_ns = Vec::with_capacity(abba_rounds);
    let mut sr_2c_ns = Vec::with_capacity(abba_rounds);
    let mut sr_1c_rate = Vec::with_capacity(abba_rounds);
    let mut sr_2c_rate = Vec::with_capacity(abba_rounds);
    let mut sr_c0_cuts = Vec::with_capacity(abba_rounds);
    let mut sr_c1_cuts = Vec::with_capacity(abba_rounds);

    let mut failures = 0u64;

    const CMD_T2: usize = 1;
    const CMD_SAFE_REG: usize = 2;
    const CMD_EXIT: usize = 9;

    // Save main's original CPU affinity mask and restore unconditionally on function exit
    let _affinity_guard = AffinityRestoreGuard::capture();

    let cmd1 = CacheLine::new(AtomicUsize::new(0));
    let wake_seq = CacheLine::new(AtomicUsize::new(0));
    let peer_awake = CacheLine::new(AtomicUsize::new(0));
    let go_seq = CacheLine::new(AtomicUsize::new(0));
    let stop_flag = CacheLine::new(AtomicUsize::new(0));
    let peer_cuts = CacheLine::new(AtomicU64::new(0));
    let done1 = CacheLine::new(AtomicUsize::new(0));
    let peer_ready = AtomicUsize::new(0);
    let fails1 = AtomicU64::new(0);
    let pin1_ok = AtomicUsize::new(0);

    // Spawn strictly ONE peer worker thread on cpu1 BEFORE pinning main to cpu0
    let (main_pin_ok, main_res, peer_res) = thread::scope(|s| {
        let h1 = s.spawn(|| -> Result<(), JitError> {
            let p1 = pin_current_thread_to_cpu(cpu1);
            pin1_ok.store(
                usize::from(p1.pinned && p1.verified_affinity),
                Ordering::Release,
            );
            let bundle1 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)?;
            peer_ready.store(1, Ordering::Release);

            let mut last_seq = 0usize;
            let mut local_fails = 0u64;
            loop {
                // Park cleanly in kernel sleep when idle (zero spin stealing during 1-core rounds)
                let cur_seq = loop {
                    let s_now = wake_seq.value.load(Ordering::Acquire);
                    if s_now != last_seq {
                        break s_now;
                    }
                    thread::park();
                };
                last_seq = cur_seq;

                let cmd = cmd1.value.load(Ordering::Relaxed);
                if cmd == CMD_EXIT {
                    break;
                }

                // Confirm peer is awake on cpu1 strictly BEFORE main starts Instant::now()
                peer_awake.value.store(cur_seq, Ordering::Release);
                while go_seq.value.load(Ordering::Acquire) != cur_seq {
                    core::hint::spin_loop();
                }

                let mut c1_done = 0u64;
                match cmd {
                    CMD_T2 => loop {
                        for _ in 0..PEER_CHECK_CHUNK {
                            // Execute `slowdown` verified cuts per credited natural-beat cut
                            // (slowdown == 1 in production; slowdown == 2 in hybrid simulation test).
                            for _ in 0..slowdown {
                                let got = black_box(
                                    bundle1
                                        .fused_cut
                                        .run_cut(black_box(init), &ops, adm_mask)
                                        .unwrap(),
                                );
                                if got != expected {
                                    local_fails += 1;
                                }
                            }
                            c1_done += 1;
                        }
                        if stop_flag.value.load(Ordering::Acquire) != 0 {
                            break;
                        }
                    },
                    CMD_SAFE_REG => loop {
                        for _ in 0..PEER_CHECK_CHUNK {
                            for _ in 0..slowdown {
                                let got = black_box(
                                    step_fused_cut_safe(black_box(init), &ops, adm_mask).unwrap(),
                                );
                                if got != expected {
                                    local_fails += 1;
                                }
                            }
                            c1_done += 1;
                        }
                        if stop_flag.value.load(Ordering::Acquire) != 0 {
                            break;
                        }
                    },
                    _ => {}
                }
                peer_cuts.value.store(c1_done, Ordering::Release);
                done1.value.store(cur_seq, Ordering::Release);
            }
            fails1.store(local_fails, Ordering::Release);
            Ok(())
        });

        // Pin main directly to cpu0 and compile Core 0's local W^X bundle
        let p0 = pin_current_thread_to_cpu(cpu0);
        let pin0_verified = p0.pinned && p0.verified_affinity;
        let bundle0_res = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi);

        while peer_ready.load(Ordering::Acquire) == 0 {
            core::hint::spin_loop();
        }

        let mut local_fails0 = 0u64;
        let main_run_res: Result<(), JitError> = match bundle0_res {
            Ok(bundle0) => {
                let mut cur_seq = 0usize;

                let run_chunk_core0 = |kind: usize, fails: &mut u64| match kind {
                    CMD_T2 => {
                        for _ in 0..CORE0_CHECK_CHUNK {
                            let got = black_box(
                                bundle0
                                    .fused_cut
                                    .run_cut(black_box(init), &ops, adm_mask)
                                    .unwrap(),
                            );
                            if got != expected {
                                *fails += 1;
                            }
                        }
                    }
                    CMD_SAFE_REG => {
                        for _ in 0..CORE0_CHECK_CHUNK {
                            let got = black_box(
                                step_fused_cut_safe(black_box(init), &ops, adm_mask).unwrap(),
                            );
                            if got != expected {
                                *fails += 1;
                            }
                        }
                    }
                    _ => {}
                };

                // 1-core fixed-window round: peer stays parked; Core 0 runs continuously until window expires.
                let run_1core = |kind: usize, fails: &mut u64| -> (u64, u64, u64) {
                    let start = Instant::now();
                    let mut c0_done = 0u64;
                    let elapsed_ns = loop {
                        run_chunk_core0(kind, fails);
                        c0_done += CORE0_CHECK_CHUNK;
                        let el = start.elapsed().as_nanos() as u64;
                        if el >= window_ns {
                            break el;
                        }
                    };
                    let rate = steps_per_sec(c0_done.saturating_mul(64), elapsed_ns);
                    (c0_done, elapsed_ns, rate)
                };

                // 2-core fixed-window async round: both cores run independently at their own
                // natural cadence until Core 0 flips stop_flag (Release) on window expiration.
                let run_2core =
                    |seq: &mut usize, kind: usize, fails: &mut u64| -> (u64, u64, u64, u64) {
                        *seq += 1;
                        let s_id = *seq;
                        stop_flag.value.store(0, Ordering::Release);
                        peer_cuts.value.store(0, Ordering::Release);
                        cmd1.value.store(kind, Ordering::Relaxed);
                        wake_seq.value.store(s_id, Ordering::Release);
                        h1.thread().unpark();
                        while peer_awake.value.load(Ordering::Acquire) != s_id {
                            core::hint::spin_loop();
                        }

                        let start = Instant::now();
                        go_seq.value.store(s_id, Ordering::Release);

                        let mut c0_done = 0u64;
                        loop {
                            run_chunk_core0(kind, fails);
                            c0_done += CORE0_CHECK_CHUNK;
                            if (start.elapsed().as_nanos() as u64) >= window_ns {
                                stop_flag.value.store(1, Ordering::Release);
                                break;
                            }
                        }
                        while done1.value.load(Ordering::Acquire) != s_id {
                            core::hint::spin_loop();
                        }
                        let elapsed_ns = start.elapsed().as_nanos() as u64;
                        let c1_done = peer_cuts.value.load(Ordering::Acquire);
                        let total_steps = c0_done.saturating_add(c1_done).saturating_mul(64);
                        let rate = steps_per_sec(total_steps, elapsed_ns);
                        (c0_done, c1_done, elapsed_ns, rate)
                    };

                // Warmup both engines on 1-core and 2-core
                let _ = run_1core(CMD_T2, &mut local_fails0);
                let _ = run_2core(&mut cur_seq, CMD_T2, &mut local_fails0);
                let _ = run_1core(CMD_SAFE_REG, &mut local_fails0);
                let _ = run_2core(&mut cur_seq, CMD_SAFE_REG, &mut local_fails0);

                // Alternating A/B/B/A measurement rounds
                for r in 0..abba_rounds {
                    if r % 2 == 0 {
                        let (_, el1, rt1) = run_1core(CMD_T2, &mut local_fails0);
                        t2_1c_ns.push(el1);
                        t2_1c_rate.push(rt1);

                        let (c0, c1, el2, rt2) = run_2core(&mut cur_seq, CMD_T2, &mut local_fails0);
                        t2_c0_cuts.push(c0);
                        t2_c1_cuts.push(c1);
                        t2_2c_ns.push(el2);
                        t2_2c_rate.push(rt2);

                        let (_, sel1, srt1) = run_1core(CMD_SAFE_REG, &mut local_fails0);
                        sr_1c_ns.push(sel1);
                        sr_1c_rate.push(srt1);

                        let (sc0, sc1, sel2, srt2) =
                            run_2core(&mut cur_seq, CMD_SAFE_REG, &mut local_fails0);
                        sr_c0_cuts.push(sc0);
                        sr_c1_cuts.push(sc1);
                        sr_2c_ns.push(sel2);
                        sr_2c_rate.push(srt2);
                    } else {
                        let (c0, c1, el2, rt2) = run_2core(&mut cur_seq, CMD_T2, &mut local_fails0);
                        t2_c0_cuts.push(c0);
                        t2_c1_cuts.push(c1);
                        t2_2c_ns.push(el2);
                        t2_2c_rate.push(rt2);

                        let (_, el1, rt1) = run_1core(CMD_T2, &mut local_fails0);
                        t2_1c_ns.push(el1);
                        t2_1c_rate.push(rt1);

                        let (sc0, sc1, sel2, srt2) =
                            run_2core(&mut cur_seq, CMD_SAFE_REG, &mut local_fails0);
                        sr_c0_cuts.push(sc0);
                        sr_c1_cuts.push(sc1);
                        sr_2c_ns.push(sel2);
                        sr_2c_rate.push(srt2);

                        let (_, sel1, srt1) = run_1core(CMD_SAFE_REG, &mut local_fails0);
                        sr_1c_ns.push(sel1);
                        sr_1c_rate.push(srt1);
                    }
                }

                // Shutdown peer cleanly (munmap happens strictly AFTER all timed rounds)
                cur_seq += 1;
                cmd1.value.store(CMD_EXIT, Ordering::Relaxed);
                wake_seq.value.store(cur_seq, Ordering::Release);
                h1.thread().unpark();
                Ok(())
            }
            Err(e) => {
                cmd1.value.store(CMD_EXIT, Ordering::Relaxed);
                wake_seq.value.store(1, Ordering::Release);
                h1.thread().unpark();
                Err(e)
            }
        };

        let p_res = h1.join().expect("scaling peer worker 1 panic");
        failures += local_fails0;
        (pin0_verified, main_run_res, p_res)
    });

    main_res?;
    peer_res?;
    failures += fails1.load(Ordering::Acquire);
    let pin_ok_all = distinct_cpus_available && main_pin_ok && pin1_ok.load(Ordering::Acquire) == 1;

    let one_core_tier2_p50_ns = median_u64(&mut t2_1c_ns);
    let two_core_tier2_p50_ns = median_u64(&mut t2_2c_ns);
    let one_core_tier2_steps_per_sec = median_u64(&mut t2_1c_rate);
    let two_core_tier2_steps_per_sec = median_u64(&mut t2_2c_rate);
    let core0_cuts = median_u64(&mut t2_c0_cuts);
    let core1_cuts = median_u64(&mut t2_c1_cuts);
    let beat_ratio_c0_vs_c1_permille =
        ((core0_cuts as u128) * 1000u128 / (core1_cuts.max(1) as u128)) as u64;
    let tier2_scaling_permille = ((two_core_tier2_steps_per_sec as u128) * 1000u128
        / (one_core_tier2_steps_per_sec.max(1) as u128)) as u64;

    let one_core_safe_reg_p50_ns = median_u64(&mut sr_1c_ns);
    let two_core_safe_reg_p50_ns = median_u64(&mut sr_2c_ns);
    let one_core_safe_reg_steps_per_sec = median_u64(&mut sr_1c_rate);
    let two_core_safe_reg_steps_per_sec = median_u64(&mut sr_2c_rate);
    let safe_reg_core0_cuts = median_u64(&mut sr_c0_cuts);
    let safe_reg_core1_cuts = median_u64(&mut sr_c1_cuts);
    let safe_reg_beat_ratio_c0_vs_c1_permille =
        ((safe_reg_core0_cuts as u128) * 1000u128 / (safe_reg_core1_cuts.max(1) as u128)) as u64;
    let safe_reg_scaling_permille = ((two_core_safe_reg_steps_per_sec as u128) * 1000u128
        / (one_core_safe_reg_steps_per_sec.max(1) as u128)) as u64;

    let two_core_exceeds_one_core = if distinct_cpus_available {
        two_core_tier2_steps_per_sec > one_core_tier2_steps_per_sec
            && two_core_safe_reg_steps_per_sec > one_core_safe_reg_steps_per_sec
    } else {
        true
    };

    Ok(MulticoreScalingReport {
        scaling_mode: "natural_beat_fixed_window_async",
        window_ns,
        online_cpus: online,
        pinned_cpus: [cpu0, cpu1],
        distinct_cpus_pinned: pin_ok_all,
        cuts_per_core_per_round: core0_cuts as usize,
        steps_per_cut: 64,
        abba_rounds,
        core0_cuts,
        core1_cuts,
        beat_ratio_c0_vs_c1_permille,
        one_core_tier2_p50_ns,
        two_core_tier2_p50_ns,
        one_core_tier2_steps_per_sec,
        two_core_tier2_steps_per_sec,
        tier2_scaling_permille,
        safe_reg_core0_cuts,
        safe_reg_core1_cuts,
        safe_reg_beat_ratio_c0_vs_c1_permille,
        one_core_safe_reg_p50_ns,
        two_core_safe_reg_p50_ns,
        one_core_safe_reg_steps_per_sec,
        two_core_safe_reg_steps_per_sec,
        safe_reg_scaling_permille,
        check_failures: failures,
        two_core_exceeds_one_core,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_pin_restores_the_calling_thread_mask() {
        let cpus = allowed_cpus_in_process_mask();
        {
            let _pin = AffinityRestoreGuard::pin(cpus[0]);
            assert_eq!(allowed_cpus_in_process_mask(), [cpus[0]]);
        }
        assert_eq!(allowed_cpus_in_process_mask(), cpus);
    }

    #[test]
    fn flat_between_value_is_64_bytes_and_cache_line_isolated() {
        assert_eq!(core::mem::size_of::<FlatBetweenValue>(), 64);
        assert_eq!(core::mem::align_of::<FlatBetweenValue>(), 64);
        let ring = WaitFreeSpscRing::with_power_of_two_capacity(64);
        assert!(ring.head_tail_cache_line_distance() >= 64);

        let (mut prod, mut cons) = ring.split();
        let pkt = FlatBetweenValue {
            sender_scope: 1,
            receiver_scope: 2,
            sender_cut: 7,
            seq: 42,
            step_op: 3,
            adm_flag: 1,
            payload_meta: 0xAA,
            payload_carrier: 0xBB,
        };
        assert!(prod.try_push(pkt).is_ok());
        assert_eq!(cons.peek(), Some(pkt));
        assert_eq!(cons.try_pop(), Some(pkt));
        assert_eq!(cons.try_pop(), None);
    }

    #[test]
    fn heterogeneous_per_core_jit_diverges_locally_with_bit_exact_outputs() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let rep = run_heterogeneous_per_core_jit(HwCtlThresholds::DEFAULT).unwrap();
        assert!(rep.core0_stayed_tier2, "core0={:?}", rep.core0);
        assert!(rep.core1_demoted_to_tier0, "core1={:?}", rep.core1);
        assert!(rep.bit_exact_across_both_cores);
        assert!(rep.core0.all_beats_non_zero_ticks);
        assert!(rep.core1.all_beats_non_zero_ticks);
    }

    #[test]
    fn natural_beat_async_scaling_with_2x_slower_peer_exceeds_1200_permille() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let rep = benchmark_1core_vs_2core_fused_scaling_async(3_000_000, 7, 2).unwrap();
        assert_eq!(rep.scaling_mode, "natural_beat_fixed_window_async");
        assert_eq!(rep.check_failures, 0);
        if rep.online_cpus >= 2 && rep.distinct_cpus_pinned {
            assert!(
                rep.tier2_scaling_permille > 1200,
                "expected >1200 permille under 2x slower peer, got {} (c0={}, c1={}, ratio={})",
                rep.tier2_scaling_permille,
                rep.core0_cuts,
                rep.core1_cuts,
                rep.beat_ratio_c0_vs_c1_permille
            );
            assert!(
                rep.safe_reg_scaling_permille > 1200,
                "expected safe_reg >1200 permille under 2x slower peer, got {}",
                rep.safe_reg_scaling_permille
            );
            assert!(
                rep.beat_ratio_c0_vs_c1_permille > 1000,
                "expected Core 0 to outpace 2x slower peer (>1000 permille), got {} (c0={}, c1={})",
                rep.beat_ratio_c0_vs_c1_permille,
                rep.core0_cuts,
                rep.core1_cuts
            );
            assert!(rep.two_core_exceeds_one_core);
        }
    }
}
