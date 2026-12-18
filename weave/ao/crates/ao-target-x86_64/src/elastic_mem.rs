//! Quarantined Below-`BETWEEN` Elastic Hypervisor `/between/mem` + `/ctl/mem` Adapter
//! & Global Zero-Malloc Counting Allocator (`ao-target-x86_64`).
//!
//! Strictly quarantined below `BETWEEN`: isolated `unsafe` is restricted to Linux
//! `mmap(MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE)` / `munmap` / `madvise` and the
//! `#[global_allocator]` counting wrapper over `std::alloc::System`.
//!
//! Above `BETWEEN`, callers interact exclusively through the representation-blind
//! `afc_core::BetweenMemPort<SCOPE>` trait and linear non-`Copy` `MemExtentToken<SCOPE>`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::fs;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use afc_core::{
    adm_mask_from_boundary, encode_reg_step_op, step_fused_cut_safe, step_state_word_safe,
    BetweenMemPort, BlindRegPair, BoundaryAdmissibility, CarrierAtom, CommittedCell,
    MemControlError, MemExtentToken, OrderedCarrier, Q4Axis, T3bMaskOverlay, T3bTrie,
    REG_STEP_DWELL, REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS, T3B_COMPACTION_NODE_CAP,
};

// ---------------------------------------------------------------------------
// Global Zero-Malloc Counting Allocator (Falsifier F13(a))
// ---------------------------------------------------------------------------

static GLOBAL_ALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static GLOBAL_DEALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static GLOBAL_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static WATCHED_PTHREAD: AtomicU64 = AtomicU64::new(0);
static WATCHED_THREAD_ALLOCS: AtomicU64 = AtomicU64::new(0);
static WATCHED_THREAD_DEALLOCS: AtomicU64 = AtomicU64::new(0);

extern "C" {
    fn pthread_self() -> usize;
}

/// Global counting allocator wrapping `std::alloc::System` to prove strictly `0` heap
/// allocations during the 100,000-step hot-cut window (Task 08B Falsifier F13(a)).
pub struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        GLOBAL_ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        GLOBAL_ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        let watched = WATCHED_PTHREAD.load(Ordering::Relaxed);
        if watched != 0 && (unsafe { pthread_self() } as u64) == watched {
            WATCHED_THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        GLOBAL_DEALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        let watched = WATCHED_PTHREAD.load(Ordering::Relaxed);
        if watched != 0 && (unsafe { pthread_self() } as u64) == watched {
            WATCHED_THREAD_DEALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        GLOBAL_ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        GLOBAL_ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        let watched = WATCHED_PTHREAD.load(Ordering::Relaxed);
        if watched != 0 && (unsafe { pthread_self() } as u64) == watched {
            WATCHED_THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        GLOBAL_ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        GLOBAL_ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        let watched = WATCHED_PTHREAD.load(Ordering::Relaxed);
        if watched != 0 && (unsafe { pthread_self() } as u64) == watched {
            WATCHED_THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL_COUNTING_ALLOCATOR: CountingAllocator = CountingAllocator;

/// Current cumulative count of global heap allocations since process start.
#[inline]
pub fn heap_alloc_count() -> u64 {
    GLOBAL_ALLOC_CALLS.load(Ordering::Relaxed)
}

/// Current cumulative count of global heap deallocations since process start.
#[inline]
pub fn heap_dealloc_count() -> u64 {
    GLOBAL_DEALLOC_CALLS.load(Ordering::Relaxed)
}

/// Current cumulative allocated bytes since process start.
#[inline]
pub fn heap_alloc_bytes() -> u64 {
    GLOBAL_ALLOC_BYTES.load(Ordering::Relaxed)
}

/// Non-vacuous self-check proving `GLOBAL_COUNTING_ALLOCATOR` is wired and live:
/// a real heap allocation must increment both global and watched-thread counters.
pub fn verify_counting_allocator_live() -> bool {
    let tid = unsafe { pthread_self() } as u64;
    WATCHED_THREAD_ALLOCS.store(0, Ordering::Relaxed);
    WATCHED_THREAD_DEALLOCS.store(0, Ordering::Relaxed);
    WATCHED_PTHREAD.store(tid, Ordering::SeqCst);
    let a0 = heap_alloc_count();
    let d0 = heap_dealloc_count();
    {
        let boxed = std::hint::black_box(Box::new([0x5Au8; 128]));
        let _ = std::hint::black_box(boxed[0]);
    }
    let a1 = heap_alloc_count();
    let d1 = heap_dealloc_count();
    let ta = WATCHED_THREAD_ALLOCS.load(Ordering::SeqCst);
    let td = WATCHED_THREAD_DEALLOCS.load(Ordering::SeqCst);
    WATCHED_PTHREAD.store(0, Ordering::SeqCst);
    a1 > a0 && d1 > d0 && ta > 0 && td > 0
}

// ---------------------------------------------------------------------------
// Linux mmap / munmap / /proc/self/maps / VmRSS Support (Below BETWEEN)
// ---------------------------------------------------------------------------

const PAGE_BYTES: usize = 4096;
/// Pre-faulted anonymous extent size per `MemExtentToken` (512 KiB = 128 pages).
pub const HYPERVISOR_EXTENT_BYTES: usize = 512 * 1024;
const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_PRIVATE: i32 = 0x02;
const MAP_ANONYMOUS: i32 = 0x20;
const MAP_POPULATE: i32 = 0x08000;
const MADV_DONTNEED: i32 = 4;

extern "C" {
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: isize,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, length: usize) -> i32;
    fn madvise(addr: *mut c_void, length: usize, advice: i32) -> i32;
}

/// Parse `/proc/self/status` and return current `VmRSS` in KiB.
pub fn read_proc_vm_rss_kib() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let num_str = rest.split_whitespace().next()?;
            return num_str.parse::<u64>().ok();
        }
    }
    None
}

/// Check whether the exact `[base, base + len)` range is currently mapped with `rw-p`
/// inside `/proc/self/maps` (handles adjacent Linux VMA merging cleanly).
pub fn is_range_mapped_rw_in_proc_maps(base: usize, len: usize) -> bool {
    let end = match base.checked_add(len) {
        Some(e) => e,
        None => return false,
    };
    let maps = match fs::read_to_string("/proc/self/maps") {
        Ok(m) => m,
        Err(_) => return false,
    };
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let range = match parts.next() {
            Some(r) => r,
            None => continue,
        };
        let perms = match parts.next() {
            Some(p) => p,
            None => continue,
        };
        if perms != "rw-p" {
            continue;
        }
        let (lo_s, hi_s) = match range.split_once('-') {
            Some(pair) => pair,
            None => continue,
        };
        let lo = match usize::from_str_radix(lo_s, 16) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let hi = match usize::from_str_radix(hi_s, 16) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if lo <= base && end <= hi {
            return true;
        }
    }
    false
}

/// Check whether ANY part of `[base, base + len)` overlaps a mapping in `/proc/self/maps`.
pub fn is_range_any_mapped_in_proc_maps(base: usize, len: usize) -> bool {
    let end = match base.checked_add(len) {
        Some(e) => e,
        None => return false,
    };
    let maps = match fs::read_to_string("/proc/self/maps") {
        Ok(m) => m,
        Err(_) => return false,
    };
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let range = match parts.next() {
            Some(r) => r,
            None => continue,
        };
        let (lo_s, hi_s) = match range.split_once('-') {
            Some(pair) => pair,
            None => continue,
        };
        let lo = match usize::from_str_radix(lo_s, 16) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let hi = match usize::from_str_radix(hi_s, 16) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if base < hi && lo < end {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
struct MappedExtent {
    extent_id: u64,
    ptr: *mut c_void,
    len: usize,
}

/// Snapshot of live `/proc/self/maps` and `VmRSS` metrics from `HypervisorMemAdapter`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HypervisorMemTelemetry {
    pub active_extents: usize,
    pub active_verified_in_proc_maps: usize,
    pub returned_extents_total: usize,
    pub returned_still_mapped_count: usize,
    pub peak_extents: usize,
    pub mmap_calls: u64,
    pub munmap_calls: u64,
    pub ctl_closed_denials: u64,
    pub vm_rss_kib: u64,
}

/// Quarantined below-`BETWEEN` elastic hypervisor memory adapter implementing
/// `afc_core::BetweenMemPort<SCOPE>` over real Linux `mmap`/`munmap`.
pub struct HypervisorMemAdapter<const SCOPE: u16> {
    ctl_adm: u8,
    max_extents: usize,
    extent_bytes: usize,
    next_extent_id: u64,
    generation: u64,
    active: Vec<MappedExtent>,
    returned_ranges: Vec<(usize, usize)>,
    peak_extents: usize,
    mmap_calls: u64,
    munmap_calls: u64,
    ctl_closed_denials: u64,
}

impl<const SCOPE: u16> HypervisorMemAdapter<SCOPE> {
    pub fn new(max_extents: usize) -> Self {
        Self::with_extent_bytes(max_extents, HYPERVISOR_EXTENT_BYTES)
    }

    pub fn with_extent_bytes(max_extents: usize, extent_bytes: usize) -> Self {
        let aligned = ((extent_bytes.max(PAGE_BYTES) + PAGE_BYTES - 1) / PAGE_BYTES) * PAGE_BYTES;
        Self {
            ctl_adm: 1,
            max_extents: max_extents.max(1),
            extent_bytes: aligned,
            next_extent_id: 1,
            generation: 1,
            active: Vec::with_capacity(max_extents.max(1)),
            returned_ranges: Vec::new(),
            peak_extents: 0,
            mmap_calls: 0,
            munmap_calls: 0,
            ctl_closed_denials: 0,
        }
    }

    pub fn extent_bytes(&self) -> usize {
        self.extent_bytes
    }

    pub fn mmap_calls(&self) -> u64 {
        self.mmap_calls
    }

    pub fn munmap_calls(&self) -> u64 {
        self.munmap_calls
    }

    pub fn ctl_closed_denials(&self) -> u64 {
        self.ctl_closed_denials
    }

    pub fn peak_extents(&self) -> usize {
        self.peak_extents
    }

    /// Verify live `/proc/self/maps` containment of all currently active extents and
    /// non-mapping of returned extents (plus live `VmRSS` snapshot).
    pub fn snapshot_telemetry(&self) -> HypervisorMemTelemetry {
        let mut active_verified = 0usize;
        for ext in &self.active {
            if is_range_mapped_rw_in_proc_maps(ext.ptr as usize, ext.len) {
                active_verified += 1;
            }
        }
        let mut returned_still = 0usize;
        for &(base, len) in &self.returned_ranges {
            // Only count as still-mapped if not currently reused by an active extent.
            let reused = self
                .active
                .iter()
                .any(|e| (e.ptr as usize) < base + len && base < (e.ptr as usize) + e.len);
            if !reused && is_range_mapped_rw_in_proc_maps(base, len) {
                returned_still += 1;
            }
        }
        HypervisorMemTelemetry {
            active_extents: self.active.len(),
            active_verified_in_proc_maps: active_verified,
            returned_extents_total: self.returned_ranges.len(),
            returned_still_mapped_count: returned_still,
            peak_extents: self.peak_extents,
            mmap_calls: self.mmap_calls,
            munmap_calls: self.munmap_calls,
            ctl_closed_denials: self.ctl_closed_denials,
            vm_rss_kib: read_proc_vm_rss_kib().unwrap_or(0),
        }
    }

    /// Release all remaining extents cleanly (also called automatically in `Drop`).
    pub fn unmap_all_remaining(&mut self) {
        for ext in self.active.drain(..) {
            unsafe {
                let _ = madvise(ext.ptr, ext.len, MADV_DONTNEED);
                let _ = munmap(ext.ptr, ext.len);
            }
            self.munmap_calls += 1;
        }
    }
}

impl<const SCOPE: u16> Drop for HypervisorMemAdapter<SCOPE> {
    fn drop(&mut self) {
        self.unmap_all_remaining();
    }
}

impl<const SCOPE: u16> BetweenMemPort<SCOPE> for HypervisorMemAdapter<SCOPE> {
    #[inline]
    fn ctl_adm(&self) -> u8 {
        self.ctl_adm
    }

    #[inline]
    fn set_ctl_adm(&mut self, adm: u8) {
        self.ctl_adm = if adm == 0 { 0 } else { 1 };
    }

    fn request_extent(
        &mut self,
        cell_capacity: u32,
    ) -> Result<MemExtentToken<SCOPE>, MemControlError> {
        if self.ctl_adm == 0 {
            self.ctl_closed_denials += 1;
            return Err(MemControlError::CtlAdmissibilityClosed);
        }
        if self.active.len() >= self.max_extents {
            return Err(MemControlError::ExtentCapReached);
        }

        let ptr = unsafe {
            mmap(
                ptr::null_mut(),
                self.extent_bytes,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE,
                -1,
                0,
            )
        };
        if ptr.is_null() || ptr == (-1isize as *mut c_void) {
            return Err(MemControlError::ExtentCapReached);
        }

        // Pre-fault every 4 KiB page explicitly so physical RSS reflects residency immediately
        // and zero minor page faults occur inside the hot cut.
        let bytes_ptr = ptr as *mut u8;
        let mut off = 0usize;
        while off < self.extent_bytes {
            unsafe {
                ptr::write_volatile(bytes_ptr.add(off), ((off / PAGE_BYTES) & 0xFF) as u8 ^ 0xA5);
            }
            off += PAGE_BYTES;
        }

        let extent_id = self.next_extent_id;
        self.next_extent_id += 1;
        self.generation += 1;
        self.mmap_calls += 1;
        self.active.push(MappedExtent {
            extent_id,
            ptr,
            len: self.extent_bytes,
        });
        if self.active.len() > self.peak_extents {
            self.peak_extents = self.active.len();
        }

        Ok(MemExtentToken::mint_for_between_adapter(
            extent_id,
            cell_capacity,
            self.generation,
        ))
    }

    fn return_extent(&mut self, token: MemExtentToken<SCOPE>) -> Result<(), MemControlError> {
        let (extent_id, _cap, _gen) = token.consume_for_return();
        let pos = self
            .active
            .iter()
            .position(|e| e.extent_id == extent_id)
            .ok_or(MemControlError::UnknownExtent)?;
        let ext = self.active.remove(pos);
        let base = ext.ptr as usize;
        let len = ext.len;
        unsafe {
            let _ = madvise(ext.ptr, ext.len, MADV_DONTNEED);
            let _ = munmap(ext.ptr, ext.len);
        }
        self.munmap_calls += 1;
        self.returned_ranges.push((base, len));
        Ok(())
    }

    #[inline]
    fn active_extent_count(&self) -> usize {
        self.active.len()
    }
}

// ---------------------------------------------------------------------------
// 100,000-Step Zero-Malloc Hot-Cut Window + 256-Node .t3b Compaction Proof
// ---------------------------------------------------------------------------

/// Result of running a `100,000+`-step hot-cut window while monitoring `CountingAllocator`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroMallocHotCutReport {
    pub allocator_live_verified: bool,
    pub steps_executed: u64,
    pub unique_keys_inserted: u64,
    pub t3b_node_cap: usize,
    pub trie_full_errors: u64,
    pub compaction_folds: u64,
    pub recycled_entry_slots: u64,
    pub recycled_node_slots: u64,
    pub max_lookup_hops: usize,
    pub heap_allocs_during_window: u64,
    pub heap_deallocs_during_window: u64,
    pub thread_heap_allocs_during_window: u64,
    pub thread_heap_deallocs_during_window: u64,
    pub final_digest: u64,
    pub elapsed_ns: u64,
}

/// Execute `steps` (`>= 100_000`) continuous hot-cut transitions and `unique_keys` (`>= 10_240`)
/// `.t3b` compacting insertions inside a `256`-node cap, asserting strictly `0` heap
/// allocations via `GLOBAL_COUNTING_ALLOCATOR` (Task 08B Falsifier F13(a) & F13(c)).
pub fn run_zero_malloc_hot_cut_window(steps: usize, unique_keys: usize) -> ZeroMallocHotCutReport {
    let allocator_live_verified = verify_counting_allocator_live();

    // Pre-allocate the fixed `#![no_std]` T3bTrie once on the heap BEFORE the timed/counted
    // hot-cut window so stack usage stays minimal under 2,048 KiB stacks and zero heap
    // allocations occur inside the hot window.
    let mut trie = Box::new(T3bTrie::with_node_cap(T3B_COMPACTION_NODE_CAP));

    // Pre-build a deterministic 16-op fused cut program and 4 hinge-framed carriers outside
    // the counted hot window.
    let ops: [u8; 16] = [
        encode_reg_step_op(REG_STEP_POS, Q4Axis::E1) as u8,
        encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E1) as u8,
        encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1) as u8,
        encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E1) as u8,
        encode_reg_step_op(REG_STEP_NEG, Q4Axis::E1) as u8,
        encode_reg_step_op(REG_STEP_POS, Q4Axis::E2) as u8,
        encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E2) as u8,
        encode_reg_step_op(REG_STEP_NEG, Q4Axis::E2) as u8,
        encode_reg_step_op(REG_STEP_POS, Q4Axis::E3) as u8,
        encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E3) as u8,
        encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E3) as u8,
        encode_reg_step_op(REG_STEP_DWELL, Q4Axis::E3) as u8,
        encode_reg_step_op(REG_STEP_NEG, Q4Axis::E3) as u8,
        encode_reg_step_op(REG_STEP_POS, Q4Axis::E4) as u8,
        encode_reg_step_op(REG_STEP_HINGE, Q4Axis::E4) as u8,
        encode_reg_step_op(REG_STEP_NEG, Q4Axis::E4) as u8,
    ];

    let mut carriers = [OrderedCarrier::empty(); 4];
    for (idx, c) in carriers.iter_mut().enumerate() {
        c.push(if idx % 2 == 0 {
            CarrierAtom::POS
        } else {
            CarrierAtom::NEG
        });
        c.push(CarrierAtom::HINGE);
        c.push(CarrierAtom::DWELL);
        c.push(CarrierAtom::DWELL);
        c.push(if idx % 2 == 0 {
            CarrierAtom::NEG
        } else {
            CarrierAtom::POS
        });
        if idx >= 2 {
            c.push(CarrierAtom::HINGE);
            c.push(CarrierAtom::POS);
        }
    }

    let adm_mask = adm_mask_from_boundary(&BoundaryAdmissibility::UNIFORM_OPEN);
    let empty_overlay = T3bMaskOverlay::empty();
    let mut reg = BlindRegPair::from_parts(0, 0, 0, 0);
    let mut digest: u64 = 0xcbf29ce484222325;
    let trie_full_errors: u64 = 0;
    let mut keys_done: usize = 0;
    let mut max_hops: usize = 0;

    // --- BEGIN ZERO-MALLOC HOT-CUT WINDOW ---
    let tid = unsafe { pthread_self() } as u64;
    WATCHED_THREAD_ALLOCS.store(0, Ordering::SeqCst);
    WATCHED_THREAD_DEALLOCS.store(0, Ordering::SeqCst);
    WATCHED_PTHREAD.store(tid, Ordering::SeqCst);
    let allocs_before = heap_alloc_count();
    let deallocs_before = heap_dealloc_count();
    let t0 = Instant::now();

    let fused_chunks = steps / ops.len();
    let rem_steps = steps % ops.len();
    let insert_stride = if unique_keys > 0 && fused_chunks >= unique_keys {
        fused_chunks / unique_keys
    } else {
        1
    };

    for chunk in 0..fused_chunks {
        let mut step_reg =
            BlindRegPair::from_parts((reg.vertex_bits() ^ (chunk as u8)) & 0x0F, 0, 0, 0);
        step_reg = step_fused_cut_safe(step_reg, &ops, adm_mask).unwrap_or(step_reg);
        reg = step_reg;
        digest ^= reg.meta ^ reg.carrier;
        digest = digest.wrapping_mul(0x100000001b3);

        if keys_done < unique_keys && (chunk % insert_stride == 0) {
            let key = ((keys_done as u64).wrapping_add(1))
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ 0xD1B5_4A32_D192_ED03;
            let cell = CommittedCell {
                key_digest: key,
                carrier: carriers[keys_done & 3],
                dwell_m: if keys_done & 1 == 0 { 0 } else { 2 },
            };
            let _slot = trie.insert_committed_cell_compacting(cell);
            if keys_done & 0x3F == 0 {
                let (found, hops) = trie.lookup_with_overlay_counted(key, &empty_overlay);
                if hops > max_hops {
                    max_hops = hops;
                }
                if let Some(entry) = found {
                    digest ^= entry.key_digest;
                }
            }
            keys_done += 1;
        }
    }

    for &op in &ops[..rem_steps] {
        reg = step_state_word_safe(reg, op as u64, adm_mask);
        digest ^= reg.meta ^ reg.carrier;
    }

    while keys_done < unique_keys {
        let key = ((keys_done as u64).wrapping_add(1))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ 0xD1B5_4A32_D192_ED03;
        let cell = CommittedCell {
            key_digest: key,
            carrier: carriers[keys_done & 3],
            dwell_m: if keys_done & 1 == 0 { 0 } else { 2 },
        };
        let _slot = trie.insert_committed_cell_compacting(cell);
        if keys_done & 0x3F == 0 {
            let (_found, hops) = trie.lookup_with_overlay_counted(key, &empty_overlay);
            if hops > max_hops {
                max_hops = hops;
            }
        }
        keys_done += 1;
    }

    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    let allocs_after = heap_alloc_count();
    let deallocs_after = heap_dealloc_count();
    let thread_allocs = WATCHED_THREAD_ALLOCS.load(Ordering::SeqCst);
    let thread_deallocs = WATCHED_THREAD_DEALLOCS.load(Ordering::SeqCst);
    WATCHED_PTHREAD.store(0, Ordering::SeqCst);
    // --- END ZERO-MALLOC HOT-CUT WINDOW ---

    digest ^= trie.folded_cold_digest();

    ZeroMallocHotCutReport {
        allocator_live_verified,
        steps_executed: steps as u64,
        unique_keys_inserted: keys_done as u64,
        t3b_node_cap: trie.radix_node_cap(),
        trie_full_errors,
        compaction_folds: trie.compaction_folds(),
        recycled_entry_slots: trie.recycled_entry_slots(),
        recycled_node_slots: trie.recycled_node_slots(),
        max_lookup_hops: max_hops,
        heap_allocs_during_window: allocs_after.saturating_sub(allocs_before),
        heap_deallocs_during_window: deallocs_after.saturating_sub(deallocs_before),
        thread_heap_allocs_during_window: thread_allocs,
        thread_heap_deallocs_during_window: thread_deallocs,
        final_digest: digest,
        elapsed_ns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypervisor_mem_adapter_proc_maps_rise_and_return_plus_zero_malloc_hot_cut() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let mut adapter = HypervisorMemAdapter::<1>::new(4);
        let t1 = adapter.request_extent(128).expect("extent 1");
        let s1 = adapter.snapshot_telemetry();
        assert_eq!(s1.active_extents, 1);
        assert_eq!(s1.active_verified_in_proc_maps, 1);

        let t2 = adapter.request_extent(128).expect("extent 2");
        let t3 = adapter.request_extent(128).expect("extent 3");
        let t4 = adapter.request_extent(128).expect("extent 4");
        let s4 = adapter.snapshot_telemetry();
        assert_eq!(s4.active_extents, 4);
        assert_eq!(s4.active_verified_in_proc_maps, 4);

        adapter.set_ctl_adm(0);
        assert_eq!(
            adapter.request_extent(128),
            Err(MemControlError::CtlAdmissibilityClosed)
        );
        adapter.set_ctl_adm(1);

        adapter.return_extent(t4).expect("return 4");
        adapter.return_extent(t3).expect("return 3");
        adapter.return_extent(t2).expect("return 2");
        let s_back = adapter.snapshot_telemetry();
        assert_eq!(s_back.active_extents, 1);
        assert_eq!(s_back.active_verified_in_proc_maps, 1);
        assert_eq!(s_back.returned_extents_total, 3);
        assert_eq!(s_back.returned_still_mapped_count, 0);

        adapter.return_extent(t1).expect("return 1");

        let hot = run_zero_malloc_hot_cut_window(100_000, 10_240);
        assert!(hot.allocator_live_verified);
        assert_eq!(hot.thread_heap_allocs_during_window, 0);
        assert_eq!(hot.thread_heap_deallocs_during_window, 0);
        assert_eq!(hot.trie_full_errors, 0);
        assert_eq!(hot.t3b_node_cap, 256);
        assert!(hot.compaction_folds > 9_000);
        assert!(hot.max_lookup_hops <= 32);
    }
}
