//! Real Linux x86-64 W^X (`mmap(RW)` -> verify -> `mprotect(RX)` -> execute -> `munmap`)
//! multi-tier kernel runner with live `/proc/self/maps` `rw-p -> r-xp` (zero `rwxp`) proofs.
//!
//! Isolated `unsafe` is strictly confined to this module and `confinement.rs`.

use std::ffi::c_void;
use std::fs;
use std::ptr;

use afc_core::{BlindRegPair, MAX_FUSED_CUT_OPS};

use crate::scanner::{
    emit_dn02_clip_kernel_bytes, emit_fused_cut_dn02_kernel_bytes, emit_fused_cut_kernel_bytes,
    emit_fused_dn02_batch_kernel_bytes, emit_stateful_step_kernel_bytes,
    emit_trit_ledger_kernel_bytes, sha256_bytes, verify_fused_tier_machine_code,
    verify_tier_machine_code, JitError, JitTier, TierOpcodeAudit, VerifiedFusedBounds,
};

const PAGE_SIZE: usize = 4096;
const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const PROT_EXEC: i32 = 4;
const MAP_PRIVATE: i32 = 0x02;
const MAP_ANONYMOUS: i32 = 0x20;

extern "C" {
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: isize,
    ) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, length: usize) -> i32;
}

/// Live `/proc/self/maps` W^X transition proof + opcode audit recorded for an emitted RX kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WxMapsProof {
    pub tier: JitTier,
    pub perm_before: String,
    pub perm_after: String,
    pub never_rwx: bool,
    pub code_len: usize,
    pub popcnt_count: usize,
    pub vex_count: usize,
    pub sha256_hex: String,
}

/// Inspect `/proc/self/maps` for the mapping containing `addr` and return its 4-char perm field.
pub fn lookup_self_maps_perm(addr: usize) -> Option<String> {
    let maps = fs::read_to_string("/proc/self/maps").ok()?;
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let range = parts.next()?;
        let perms = parts.next()?;
        let (lo_s, hi_s) = range.split_once('-')?;
        let lo = usize::from_str_radix(lo_s, 16).ok()?;
        let hi = usize::from_str_radix(hi_s, 16).ok()?;
        if addr >= lo && addr < hi {
            return Some(perms.to_string());
        }
    }
    None
}

struct WxMapping {
    ptr: *mut c_void,
    len: usize,
    proof: WxMapsProof,
}

impl WxMapping {
    fn from_verified_tier_bytes(tier: JitTier, code: &[u8]) -> Result<Self, JitError> {
        let audit: TierOpcodeAudit = verify_tier_machine_code(tier, code)?;
        assert!(code.len() <= PAGE_SIZE, "kernel exceeds single W^X page");

        let ptr = unsafe {
            mmap(
                ptr::null_mut(),
                PAGE_SIZE,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if ptr.is_null() || ptr == (-1isize as *mut c_void) {
            return Err(JitError::MmapFailed(
                std::io::Error::last_os_error().raw_os_error().unwrap_or(-1),
            ));
        }

        let addr = ptr as usize;
        let perm_before = lookup_self_maps_perm(addr).unwrap_or_else(|| "missing".to_string());
        if perm_before != "rw-p" {
            unsafe {
                let _ = munmap(ptr, PAGE_SIZE);
            }
            return Err(JitError::WxMapsViolation(format!(
                "expected rw-p before mprotect, got {}",
                perm_before
            )));
        }

        unsafe {
            ptr::copy_nonoverlapping(code.as_ptr(), ptr as *mut u8, code.len());
        }

        let rc = unsafe { mprotect(ptr, PAGE_SIZE, PROT_READ | PROT_EXEC) };
        if rc != 0 {
            let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
            unsafe {
                let _ = munmap(ptr, PAGE_SIZE);
            }
            return Err(JitError::MprotectFailed(err));
        }

        let perm_after = lookup_self_maps_perm(addr).unwrap_or_else(|| "missing".to_string());
        if perm_after != "r-xp" {
            unsafe {
                let _ = munmap(ptr, PAGE_SIZE);
            }
            return Err(JitError::WxMapsViolation(format!(
                "expected r-xp after mprotect, got {}",
                perm_after
            )));
        }

        let never_rwx = perm_before == "rw-p" && perm_after == "r-xp";
        let proof = WxMapsProof {
            tier,
            perm_before,
            perm_after,
            never_rwx,
            code_len: code.len(),
            popcnt_count: audit.popcnt_count,
            vex_count: audit.vex_count,
            sha256_hex: audit.sha256_hex,
        };
        Ok(Self {
            ptr,
            len: PAGE_SIZE,
            proof,
        })
    }

    fn from_verified_fused_bytes(
        code: &[u8],
        bounds: &VerifiedFusedBounds,
    ) -> Result<Self, JitError> {
        let (audit, recheck) = verify_fused_tier_machine_code(bounds.tier(), code)?;
        if sha256_bytes(code) != bounds.sha256() || recheck != *bounds {
            return Err(JitError::WxMapsViolation(
                "VerifiedFusedBounds witness digest mismatch against emitted bytes".into(),
            ));
        }
        assert!(code.len() <= PAGE_SIZE, "fused kernel exceeds single W^X page");

        let ptr = unsafe {
            mmap(
                ptr::null_mut(),
                PAGE_SIZE,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if ptr.is_null() || ptr == (-1isize as *mut c_void) {
            return Err(JitError::MmapFailed(
                std::io::Error::last_os_error().raw_os_error().unwrap_or(-1),
            ));
        }

        let addr = ptr as usize;
        let perm_before = lookup_self_maps_perm(addr).unwrap_or_else(|| "missing".to_string());
        if perm_before != "rw-p" {
            unsafe {
                let _ = munmap(ptr, PAGE_SIZE);
            }
            return Err(JitError::WxMapsViolation(format!(
                "expected rw-p before mprotect, got {}",
                perm_before
            )));
        }

        unsafe {
            ptr::copy_nonoverlapping(code.as_ptr(), ptr as *mut u8, code.len());
        }

        let rc = unsafe { mprotect(ptr, PAGE_SIZE, PROT_READ | PROT_EXEC) };
        if rc != 0 {
            let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
            unsafe {
                let _ = munmap(ptr, PAGE_SIZE);
            }
            return Err(JitError::MprotectFailed(err));
        }

        let perm_after = lookup_self_maps_perm(addr).unwrap_or_else(|| "missing".to_string());
        if perm_after != "r-xp" {
            unsafe {
                let _ = munmap(ptr, PAGE_SIZE);
            }
            return Err(JitError::WxMapsViolation(format!(
                "expected r-xp after mprotect, got {}",
                perm_after
            )));
        }

        let never_rwx = perm_before == "rw-p" && perm_after == "r-xp";
        let proof = WxMapsProof {
            tier: bounds.tier(),
            perm_before,
            perm_after,
            never_rwx,
            code_len: code.len(),
            popcnt_count: audit.popcnt_count,
            vex_count: audit.vex_count,
            sha256_hex: audit.sha256_hex,
        };
        Ok(Self {
            ptr,
            len: PAGE_SIZE,
            proof,
        })
    }
}

impl Drop for WxMapping {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                let _ = munmap(self.ptr, self.len);
            }
            self.ptr = ptr::null_mut();
        }
    }
}

/// Verified native x86-64 W^X `RX` kernel computing read-only trit-word ledger counts.
pub struct TritLedgerRxKernel {
    mapping: WxMapping,
    entry: extern "sysv64" fn(u64) -> u64,
}

impl TritLedgerRxKernel {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        let code = emit_trit_ledger_kernel_bytes(tier);
        let mapping = WxMapping::from_verified_tier_bytes(tier, &code)?;
        let entry: extern "sysv64" fn(u64) -> u64 = unsafe { std::mem::transmute(mapping.ptr) };
        Ok(Self { mapping, entry })
    }

    pub fn compile() -> Result<Self, JitError> {
        Self::compile_for_tier(JitTier::Tier2Bmi)
    }

    #[inline]
    pub fn call(&self, trit_word: u64) -> u64 {
        (self.entry)(trit_word)
    }

    pub fn proof(&self) -> &WxMapsProof {
        &self.mapping.proof
    }
}

/// Verified native x86-64 W^X `RX` stateful blind Q4 register transition kernel
/// operating on arbitrary runtime `(meta, carrier, step_op, adm_mask) -> BlindRegPair`.
pub struct StatefulStepRxKernel {
    mapping: WxMapping,
    entry: extern "sysv64" fn(u64, u64, u64, u64) -> BlindRegPair,
}

impl StatefulStepRxKernel {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        let code = emit_stateful_step_kernel_bytes(tier);
        let mapping = WxMapping::from_verified_tier_bytes(tier, &code)?;
        let entry: extern "sysv64" fn(u64, u64, u64, u64) -> BlindRegPair =
            unsafe { std::mem::transmute(mapping.ptr) };
        Ok(Self { mapping, entry })
    }

    #[inline]
    pub fn step(&self, state: BlindRegPair, step_op: u64, adm_mask: u64) -> BlindRegPair {
        (self.entry)(state.meta, state.carrier, step_op, adm_mask)
    }

    pub fn proof(&self) -> &WxMapsProof {
        &self.mapping.proof
    }
}

/// Verified native x86-64 W^X `RX` DN02 window-clipping kernel operating on arbitrary
/// `(trit_word, width) -> plus | (minus << 8) | (P << 16) | (Q << 24)`.
pub struct Dn02ClipRxKernel {
    mapping: WxMapping,
    entry: extern "sysv64" fn(u64, u64) -> u64,
}

impl Dn02ClipRxKernel {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        let code = emit_dn02_clip_kernel_bytes(tier);
        let mapping = WxMapping::from_verified_tier_bytes(tier, &code)?;
        let entry: extern "sysv64" fn(u64, u64) -> u64 = unsafe { std::mem::transmute(mapping.ptr) };
        Ok(Self { mapping, entry })
    }

    #[inline]
    pub fn clip(&self, trit_word: u64, width: u64) -> u64 {
        (self.entry)(trit_word, width)
    }

    pub fn proof(&self) -> &WxMapsProof {
        &self.mapping.proof
    }
}

/// Complete W^X `RX` kernel bundle for a single authorized hardware ISA tier.
pub struct TierKernelBundle {
    pub tier: JitTier,
    pub stateful_step: StatefulStepRxKernel,
    pub dn02_clip: Dn02ClipRxKernel,
    pub trit_ledger: TritLedgerRxKernel,
}

impl TierKernelBundle {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        Ok(Self {
            tier,
            stateful_step: StatefulStepRxKernel::compile_for_tier(tier)?,
            dn02_clip: Dn02ClipRxKernel::compile_for_tier(tier)?,
            trit_ledger: TritLedgerRxKernel::compile_for_tier(tier)?,
        })
    }

    pub fn total_popcnt_ops(&self) -> usize {
        self.stateful_step.proof().popcnt_count
            + self.dn02_clip.proof().popcnt_count
            + self.trit_ledger.proof().popcnt_count
    }

    pub fn total_vex_ops(&self) -> usize {
        self.stateful_step.proof().vex_count
            + self.dn02_clip.proof().vex_count
            + self.trit_ledger.proof().vex_count
    }

    pub fn all_strict_wx(&self) -> bool {
        let ok = |p: &WxMapsProof| p.perm_before == "rw-p" && p.perm_after == "r-xp" && p.never_rwx;
        ok(self.stateful_step.proof())
            && ok(self.dn02_clip.proof())
            && ok(self.trit_ledger.proof())
    }
}

/// Verified native x86-64 W^X `RX` fused multi-step cut loop kernel executing up to 64
/// atomic transitions in ONE `RX` entry (`zero` per-step FFI calls inside the cut).
///
/// Constructible ONLY with a sealed `VerifiedFusedBounds` witness (`cf17` -> `E0308`).
pub struct FusedCutRxKernel {
    mapping: WxMapping,
    bounds: VerifiedFusedBounds,
    entry: extern "sysv64" fn(u64, u64, *const u8, u64, u64) -> BlindRegPair,
}

impl FusedCutRxKernel {
    pub fn from_verified(code: &[u8], bounds: VerifiedFusedBounds) -> Result<Self, JitError> {
        let mapping = WxMapping::from_verified_fused_bytes(code, &bounds)?;
        let entry: extern "sysv64" fn(u64, u64, *const u8, u64, u64) -> BlindRegPair =
            unsafe { std::mem::transmute(mapping.ptr) };
        Ok(Self {
            mapping,
            bounds,
            entry,
        })
    }

    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        let code = emit_fused_cut_kernel_bytes(tier);
        let (_, bounds) = verify_fused_tier_machine_code(tier, &code)?;
        Self::from_verified(&code, bounds)
    }

    #[inline]
    pub fn run_cut(
        &self,
        state: BlindRegPair,
        ops: &[u8],
        adm_mask: u64,
    ) -> Option<BlindRegPair> {
        if ops.len() > MAX_FUSED_CUT_OPS {
            return None;
        }
        Some((self.entry)(
            state.meta,
            state.carrier,
            ops.as_ptr(),
            ops.len() as u64,
            adm_mask,
        ))
    }

    pub fn proof(&self) -> &WxMapsProof {
        &self.mapping.proof
    }

    pub fn bounds(&self) -> &VerifiedFusedBounds {
        &self.bounds
    }
}

/// Compile-time-guarded constructor requiring `VerifiedFusedBounds` (`cf17` -> `E0308`).
pub fn construct_fused_cut_kernel(
    code: &[u8],
    bounds: VerifiedFusedBounds,
) -> Result<FusedCutRxKernel, JitError> {
    FusedCutRxKernel::from_verified(code, bounds)
}

/// Verified native x86-64 W^X `RX` fused multi-step cut + inline tier-specific DN02 clip kernel.
pub struct FusedCutDn02RxKernel {
    mapping: WxMapping,
    bounds: VerifiedFusedBounds,
    entry: extern "sysv64" fn(u64, u64, *const u8, u64, u64, u64) -> u64,
}

impl FusedCutDn02RxKernel {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        let code = emit_fused_cut_dn02_kernel_bytes(tier);
        let (_, bounds) = verify_fused_tier_machine_code(tier, &code)?;
        let mapping = WxMapping::from_verified_fused_bytes(&code, &bounds)?;
        let entry: extern "sysv64" fn(u64, u64, *const u8, u64, u64, u64) -> u64 =
            unsafe { std::mem::transmute(mapping.ptr) };
        Ok(Self {
            mapping,
            bounds,
            entry,
        })
    }

    #[inline]
    pub fn run_cut_dn02(
        &self,
        state: BlindRegPair,
        ops: &[u8],
        adm_mask: u64,
        width: u64,
    ) -> Option<u64> {
        if ops.len() > MAX_FUSED_CUT_OPS {
            return None;
        }
        Some((self.entry)(
            state.meta,
            state.carrier,
            ops.as_ptr(),
            ops.len() as u64,
            adm_mask,
            width,
        ))
    }

    pub fn proof(&self) -> &WxMapsProof {
        &self.mapping.proof
    }

    pub fn bounds(&self) -> &VerifiedFusedBounds {
        &self.bounds
    }
}

/// Verified native x86-64 W^X `RX` fused multi-word DN02 batch kernel (up to 64 words per RX entry).
pub struct FusedDn02BatchRxKernel {
    mapping: WxMapping,
    bounds: VerifiedFusedBounds,
    entry: extern "sysv64" fn(*const u64, u64, u64) -> u64,
}

impl FusedDn02BatchRxKernel {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        let code = emit_fused_dn02_batch_kernel_bytes(tier);
        let (_, bounds) = verify_fused_tier_machine_code(tier, &code)?;
        let mapping = WxMapping::from_verified_fused_bytes(&code, &bounds)?;
        let entry: extern "sysv64" fn(*const u64, u64, u64) -> u64 =
            unsafe { std::mem::transmute(mapping.ptr) };
        Ok(Self {
            mapping,
            bounds,
            entry,
        })
    }

    #[inline]
    pub fn run_batch(&self, words: &[u64], width: u64) -> Option<u64> {
        if words.len() > MAX_FUSED_CUT_OPS {
            return None;
        }
        Some((self.entry)(words.as_ptr(), words.len() as u64, width))
    }

    pub fn proof(&self) -> &WxMapsProof {
        &self.mapping.proof
    }

    pub fn bounds(&self) -> &VerifiedFusedBounds {
        &self.bounds
    }
}

/// Complete fused-cut W^X `RX` kernel bundle for one authorized hardware ISA tier.
pub struct FusedTierKernelBundle {
    pub tier: JitTier,
    pub fused_cut: FusedCutRxKernel,
    pub fused_cut_dn02: FusedCutDn02RxKernel,
    pub fused_dn02_batch: FusedDn02BatchRxKernel,
}

impl FusedTierKernelBundle {
    pub fn compile_for_tier(tier: JitTier) -> Result<Self, JitError> {
        Ok(Self {
            tier,
            fused_cut: FusedCutRxKernel::compile_for_tier(tier)?,
            fused_cut_dn02: FusedCutDn02RxKernel::compile_for_tier(tier)?,
            fused_dn02_batch: FusedDn02BatchRxKernel::compile_for_tier(tier)?,
        })
    }

    pub fn total_popcnt_ops(&self) -> usize {
        self.fused_cut.proof().popcnt_count
            + self.fused_cut_dn02.proof().popcnt_count
            + self.fused_dn02_batch.proof().popcnt_count
    }

    pub fn total_vex_ops(&self) -> usize {
        self.fused_cut.proof().vex_count
            + self.fused_cut_dn02.proof().vex_count
            + self.fused_dn02_batch.proof().vex_count
    }

    pub fn total_backward_jumps(&self) -> usize {
        self.fused_cut.bounds().backward_jump_count()
            + self.fused_cut_dn02.bounds().backward_jump_count()
            + self.fused_dn02_batch.bounds().backward_jump_count()
    }

    pub fn all_strict_wx(&self) -> bool {
        let ok = |p: &WxMapsProof| p.perm_before == "rw-p" && p.perm_after == "r-xp" && p.never_rwx;
        ok(self.fused_cut.proof())
            && ok(self.fused_cut_dn02.proof())
            && ok(self.fused_dn02_batch.proof())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trit_word::TritRegisterWord;
    use afc_core::{
        dn02_clip_word_safe, encode_reg_step_op, step_state_word_safe, Q4Axis, REG_STEP_DWELL,
        REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
    };

    #[test]
    fn exhaustive_512_stateful_sweep_and_64_dn02_words_match_across_all_three_tiers() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let t0 = TierKernelBundle::compile_for_tier(JitTier::Tier0Portable).unwrap();
        let t1 = TierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt).unwrap();
        let t2 = TierKernelBundle::compile_for_tier(JitTier::Tier2Bmi).unwrap();

        assert!(t0.all_strict_wx() && t1.all_strict_wx() && t2.all_strict_wx());
        assert_eq!((t0.total_popcnt_ops(), t0.total_vex_ops()), (0, 0));
        assert!(t1.total_popcnt_ops() >= 5 && t1.total_vex_ops() == 0);
        assert!(t2.total_popcnt_ops() >= 5 && t2.total_vex_ops() >= 8);

        // Exhaustive 16 vertices x 4 axes x 4 step kinds x 2 adm (open/blocked) = 512 unseen states
        let mut tested = 0usize;
        for vertex in 0u8..16 {
            for &axis in &Q4Axis::ALL {
                for &kind in &[REG_STEP_POS, REG_STEP_NEG, REG_STEP_HINGE, REG_STEP_DWELL] {
                    for &adm_mask in &[0b11_1111u64, 0u64] {
                        let seed_len = (vertex % 11) + 1;
                        let seed_dwell = vertex.wrapping_mul(3);
                        let seed_carrier = ((vertex as u64).wrapping_mul(0x0123_4567_89AB)
                            & 0x3FFF_FFFF_FFFF_FFFF)
                            & ((1u64 << (seed_len * 2)) - 1);
                        let state_in =
                            BlindRegPair::from_parts(vertex, seed_len, seed_dwell, seed_carrier);
                        let op = encode_reg_step_op(kind, axis);

                        let safe = step_state_word_safe(state_in, op, adm_mask);
                        let r0 = t0.stateful_step.step(state_in, op, adm_mask);
                        let r1 = t1.stateful_step.step(state_in, op, adm_mask);
                        let r2 = t2.stateful_step.step(state_in, op, adm_mask);

                        assert_eq!(safe, r0, "Tier 0 mismatch at v={vertex} ax={axis:?} k={kind}");
                        assert_eq!(safe, r1, "Tier 1 mismatch at v={vertex} ax={axis:?} k={kind}");
                        assert_eq!(safe, r2, "Tier 2 mismatch at v={vertex} ax={axis:?} k={kind}");
                        if adm_mask == 0 {
                            assert_eq!(safe, state_in);
                        }
                        tested += 1;
                    }
                }
            }
        }
        assert_eq!(tested, 512);

        // 64 deterministic unseen DN02 trit words + ledger triad equivalence
        for i in 0u64..64 {
            let mut w = i.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            w ^= w >> 29;
            w &= 0x3FFF_FFFF_FFFF_FFFF; // 31 valid 2-bit lanes
            let width = (i % 9) + 2;
            let safe_dn = dn02_clip_word_safe(w, width);
            assert_eq!(t0.dn02_clip.clip(w, width), safe_dn);
            assert_eq!(t1.dn02_clip.clip(w, width), safe_dn);
            assert_eq!(t2.dn02_clip.clip(w, width), safe_dn);

            let tw = TritRegisterWord::from_raw_masked(w, 31);
            let safe_led = TritRegisterWord::pack_popcnt_triad(tw.read_only_ledger_counts());
            assert_eq!(t0.trit_ledger.call(w), safe_led);
            assert_eq!(t1.trit_ledger.call(w), safe_led);
            assert_eq!(t2.trit_ledger.call(w), safe_led);
        }
    }

    #[test]
    fn fused_cut_256_programs_and_poisoned_jump_bounds_verified() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        use afc_core::{fused_dn02_batch_safe, step_fused_cut_and_dn02_safe, step_fused_cut_safe};

        let f0 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier0Portable).unwrap();
        let f1 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier1Popcnt).unwrap();
        let f2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi).unwrap();

        assert!(f0.all_strict_wx() && f1.all_strict_wx() && f2.all_strict_wx());
        assert_eq!((f0.total_popcnt_ops(), f0.total_vex_ops()), (0, 0));
        assert!(f1.total_popcnt_ops() >= 4 && f1.total_vex_ops() == 0);
        assert!(f2.total_popcnt_ops() >= 4 && f2.total_vex_ops() >= 18);
        assert!(f0.total_backward_jumps() >= 3);
        assert!(f1.total_backward_jumps() >= 3);
        assert!(f2.total_backward_jumps() >= 3);

        // 256 deterministic unseen multi-step cut programs (lengths 1..=31)
        for p in 0usize..256 {
            let len = (p % 31) + 1;
            let mut ops = Vec::with_capacity(len);
            let mut state_seed = (p as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            for _ in 0..len {
                state_seed = state_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let kind = ((state_seed >> 32) & 3) as u64;
                let axis = Q4Axis::ALL[((state_seed >> 36) & 3) as usize];
                ops.push(encode_reg_step_op(kind, axis) as u8);
            }
            let adm_mask = match p % 4 {
                0 => 0b11_1111u64,
                1 => 0b01_1111u64, // block 0_D
                2 => 0b10_1011u64, // block 0_H and e3
                _ => 0u64,         // all blocked
            };
            let init = BlindRegPair::from_parts((p & 15) as u8, 0, (p & 7) as u8, 0);
            let safe = step_fused_cut_safe(init, &ops, adm_mask).unwrap();
            assert_eq!(f0.fused_cut.run_cut(init, &ops, adm_mask), Some(safe));
            assert_eq!(f1.fused_cut.run_cut(init, &ops, adm_mask), Some(safe));
            assert_eq!(f2.fused_cut.run_cut(init, &ops, adm_mask), Some(safe));
        }

        // OOB ops_len (> 64) fails closed everywhere
        let too_long = [0u8; 65];
        assert!(step_fused_cut_safe(BlindRegPair::ZERO, &too_long, 0b11_1111).is_none());
        assert!(f2.fused_cut.run_cut(BlindRegPair::ZERO, &too_long, 0b11_1111).is_none());

        // 64 fused cut+DN02 programs
        for p in 0usize..64 {
            let len = (p % 28) + 4;
            let mut ops = Vec::with_capacity(len);
            let mut rng = (p as u64 + 77).wrapping_mul(0x517C_C1B7_2722_0A95);
            for _ in 0..len {
                rng = rng.wrapping_mul(2862933555777941757).wrapping_add(3037000493);
                let kind = ((rng >> 40) & 3) as u64;
                let axis = Q4Axis::ALL[((rng >> 44) & 3) as usize];
                ops.push(encode_reg_step_op(kind, axis) as u8);
            }
            let width = ((p % 7) + 2) as u64;
            let adm_mask = if p % 5 == 0 { 0b10_1111 } else { 0b11_1111 };
            let (_, safe_clip) =
                step_fused_cut_and_dn02_safe(BlindRegPair::ZERO, &ops, adm_mask, width).unwrap();
            assert_eq!(
                f0.fused_cut_dn02.run_cut_dn02(BlindRegPair::ZERO, &ops, adm_mask, width),
                Some(safe_clip)
            );
            assert_eq!(
                f1.fused_cut_dn02.run_cut_dn02(BlindRegPair::ZERO, &ops, adm_mask, width),
                Some(safe_clip)
            );
            assert_eq!(
                f2.fused_cut_dn02.run_cut_dn02(BlindRegPair::ZERO, &ops, adm_mask, width),
                Some(safe_clip)
            );
        }

        // 64-word fused DN02 batch equivalence
        let mut words = [0u64; 64];
        for (i, slot) in words.iter_mut().enumerate() {
            let mut w = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            w ^= w >> 29;
            *slot = w & 0x3FFF_FFFF_FFFF_FFFF;
        }
        let safe_batch = fused_dn02_batch_safe(&words, 6).unwrap();
        assert_eq!(f0.fused_dn02_batch.run_batch(&words, 6), Some(safe_batch));
        assert_eq!(f1.fused_dn02_batch.run_batch(&words, 6), Some(safe_batch));
        assert_eq!(f2.fused_dn02_batch.run_batch(&words, 6), Some(safe_batch));

        // Falsifier F10(b): poisoned OOB backward jump & mid-instruction jump MUST fail scanner!
        let poison_oob = [0x0F, 0x85, 0x00, 0xFF, 0xFF, 0xFF, 0xC3]; // jne -256 (OOB < 0)
        assert!(matches!(
            verify_fused_tier_machine_code(JitTier::Tier2Bmi, &poison_oob),
            Err(JitError::JumpOutOfBounds { .. })
        ));
        // mov rax, rdi (3 bytes at 0..3); jne to offset 1 (mid-instruction!) at 3..9; ret at 9
        // next_pc = 9, target = 1 -> rel = -8 (0xFFFF_FFF8)
        let poison_mid = [0x48, 0x89, 0xF8, 0x0F, 0x85, 0xF8, 0xFF, 0xFF, 0xFF, 0xC3];
        assert!(matches!(
            verify_fused_tier_machine_code(JitTier::Tier2Bmi, &poison_mid),
            Err(JitError::JumpMidInstruction { offset: 3, target: 1 })
        ));
    }
}
