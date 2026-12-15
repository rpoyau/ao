#![deny(clippy::float_arithmetic)]

//! Stratum-2 Quarantined x86-64 Silicon Lowering, Exposure-Bounded 3-Tier Self-Learning JIT
//! & OS Confinement (`ao-target-x86_64`).
//!
//! This is the only crate in the workspace permitted to use
//! isolated `unsafe` (exclusively for `mmap`/`mprotect`/`munmap`, `fork`/`pipe`/`waitpid`,
//! `prctl(PR_SET_NO_NEW_PRIVS)` / `Seccomp-BPF` / `Landlock` probing, and calling verified
//! W^X `RX` machine code). Zero ambient CPUID inside confined JIT, zero floating-point
//! arithmetic, zero external network crates.

pub mod confinement;
pub mod elastic_mem;
pub mod hw_tier;
pub mod multicore;
pub mod scanner;
pub mod store_adapter;
pub mod trit_word;
pub mod wx_jit;

pub use confinement::{
    probe_landlock_abi, run_confined_rx_verification, run_landlock_ruleset_verification,
    ConfinementReport, LandlockReport,
};
pub use elastic_mem::{
    heap_alloc_bytes, heap_alloc_count, heap_dealloc_count, is_range_any_mapped_in_proc_maps,
    is_range_mapped_rw_in_proc_maps, read_proc_vm_rss_kib, run_zero_malloc_hot_cut_window,
    verify_counting_allocator_live, CountingAllocator, HypervisorMemAdapter,
    HypervisorMemTelemetry, ZeroMallocHotCutReport, HYPERVISOR_EXTENT_BYTES,
};
pub use hw_tier::{
    construct_tier2_handle, probe_rapl_passive, rdtscp_now, run_four_closed_loop_profiles,
    run_live_hw_tier0_closed_loop, sample_rapl_delta_passive, BmiCapToken,
    FourProfileLearningReport, HwCtlThresholds, HwMountNamespace, LearningProfileOutcome,
    LiveHwBeatRecord, LiveHwLoopReport, PopcntCapToken, PortableCapToken, RaplDeltaReport,
    RaplStatus, SelfLearningJitController, Tier0BeatSample, Tier2Handle, CAP_ALL_LIVE, CAP_BMI1,
    CAP_BMI2, CAP_POPCNT, CAP_PORTABLE,
};
pub use multicore::{
    allowed_cpus_list, benchmark_1core_vs_2core_fused_scaling,
    benchmark_1core_vs_2core_fused_scaling_async, online_cpu_count, pin_current_thread_to_cpu,
    run_heterogeneous_per_core_jit, CacheLine, FlatBetweenValue, HeterogeneousPerCoreJitReport,
    MulticoreScalingReport, PerCoreJitOutcome, PinOutcome, SpscConsumer, SpscProducer,
    WaitFreeSpscRing, DEFAULT_NATURAL_BEAT_WINDOW_NS,
};
pub use scanner::{
    emit_dn02_clip_kernel_bytes, emit_fused_cut_dn02_kernel_bytes, emit_fused_cut_kernel_bytes,
    emit_fused_dn02_batch_kernel_bytes, emit_stateful_step_kernel_bytes,
    emit_trit_ledger_kernel_bytes, emit_trit_ledger_popcnt_bytes, sha256_bytes, sha256_hex,
    verify_fused_tier_machine_code, verify_machine_code, verify_tier_machine_code, JitError,
    JitTier, TierOpcodeAudit, VerifiedFusedBounds,
};
pub use store_adapter::{
    AppendOnlySsdStoreAdapter, PhysicalAppendRecord, PhysicalBlockDescriptor,
    SsdStorePhysicalAudit, StoreObserveEvent, STORE_COALESCE_BATCH_SIZE, STORE_ERASE_BLOCK_BYTES,
    STORE_WRITE_BLOCK_BYTES,
};
pub use trit_word::{
    require_trit_word, TritRegisterWord, M_HI_31, M_LO_31, TRIT_LANES_MAX,
};
pub use wx_jit::{
    construct_fused_cut_kernel, Dn02ClipRxKernel, FusedCutDn02RxKernel, FusedCutRxKernel,
    FusedDn02BatchRxKernel, FusedTierKernelBundle, StatefulStepRxKernel, TierKernelBundle,
    TritLedgerRxKernel, WxMapsProof,
};

#[cfg(test)]
pub(crate) struct TestExclusiveGuard;

#[cfg(test)]
static TEST_OS_EXCLUSIVE_LOCK: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
impl TestExclusiveGuard {
    pub(crate) fn acquire() -> Self {
        use core::sync::atomic::Ordering;
        while TEST_OS_EXCLUSIVE_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            std::thread::yield_now();
        }
        Self
    }
}

#[cfg(test)]
impl Drop for TestExclusiveGuard {
    fn drop(&mut self) {
        TEST_OS_EXCLUSIVE_LOCK.store(false, core::sync::atomic::Ordering::Release);
    }
}
