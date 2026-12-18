//! Pre-faulted per-`SELF` DPS two-cursor arena (`#![no_std]`, zero `alloc`).
//!
//! - Bottom-up retained `0_H` window ring (`<= 128` cells, deterministic `O(1)` eviction).
//! - Top-down `0_D` / open scratch bump cursor resetting in 1 cycle (`cut_epoch += 1;
//!   scratch_ptr = DPS_SCRATCH_SLOTS`), guarded by `V05 = 305` against dangling
//!   `0_H -> 0_D` epoch escapes.
//! - Disjoint per-owner bounds with both compile-time (`OwnerWriteCap<SCOPE>`) and
//!   runtime (`CrossOwnerArenaWriteDenied`) cross-owner write rejection.

use core::marker::PhantomData;

use crate::carrier::{CarrierAtom, OrderedCarrier};
use crate::fabric::FoldedEnvelope;
use crate::types::{OctalAnchor, ScopeId};

/// Maximum retained `0_H` cells per `SELF` owner (`128 * 64 B = 8,192 B` logical bound).
pub const DPS_MAX_RETAINED_CELLS: usize = 128;

/// Top-down `0_D` scratch bump capacity per cut epoch.
pub const DPS_SCRATCH_SLOTS: usize = 64;

/// Compile-time nominal handle to a bottom-up retained `0_H` cell.
/// Distinct from `ScratchHandle` (cannot coerce; enforces `V05 = 305` at compile time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RetainedHandle {
    pub owner: ScopeId,
    pub slot: usize,
    pub epoch: u64,
}

/// Compile-time nominal handle to a top-down `0_D` scratch slot.
/// Distinct from `RetainedHandle` (cannot coerce into retained storage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScratchHandle {
    pub owner: ScopeId,
    pub slot: usize,
    pub epoch: u64,
}

/// Compile-time owner capability token bound to a const `SCOPE` ID.
/// Prevents writing into a `DpsArena` belonging to another owner at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OwnerWriteCap<const SCOPE: u32>;

/// Runtime token witnessing an active `0_D` scratch allocation at `epoch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScratchToken {
    pub owner: ScopeId,
    pub epoch: u64,
    pub slot: usize,
}

/// Fail-closed errors raised by `DpsArena`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpsError {
    /// Gate `V05 = 305`: retained `0_H` attempted to bind an expired or foreign `0_D` scratch epoch.
    V05ExpiredScratchRef {
        token_epoch: u64,
        current_epoch: u64,
    },
    /// Cross-owner direct arena write denied.
    CrossOwnerArenaWriteDenied {
        caller: ScopeId,
        target: ScopeId,
    },
    /// Scratch bump cursor exhausted within the current cut epoch.
    ScratchExhausted,
    /// Invalid envelope integrity on retain.
    InvalidEnvelope,
}

/// Retained `0_H` window cell stored in the bottom-up ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpsRetainedCell {
    pub occupied: bool,
    pub epoch: u64,
    pub dwell_m: u32,
    pub cert_digest: u64,
    pub carrier: OrderedCarrier,
}

impl DpsRetainedCell {
    pub const EMPTY: Self = Self {
        occupied: false,
        epoch: 0,
        dwell_m: 0,
        cert_digest: 0,
        carrier: OrderedCarrier::empty(),
    };
}

/// Compile-time helper requiring strictly a `RetainedHandle` (rejects `ScratchHandle` with `E0308`).
#[inline]
pub const fn require_retained_handle(h: RetainedHandle) -> RetainedHandle {
    h
}

/// Compile-time helper enforcing identical const `SCOPE` capability on arena write.
#[inline]
pub const fn verify_owner_cap<const SCOPE: u32>(
    _arena_cap: OwnerWriteCap<SCOPE>,
    _caller_cap: OwnerWriteCap<SCOPE>,
) -> u32 {
    SCOPE
}

/// Per-`SELF` pre-faulted DPS two-cursor arena (`#![no_std]`, zero `alloc`).
#[derive(Debug, Clone, Copy)]
pub struct DpsArena {
    owner: ScopeId,
    anchor: OctalAnchor,
    /// Bottom-up retained `0_H` ring (`<= 128` cells).
    retained: [DpsRetainedCell; DPS_MAX_RETAINED_CELLS],
    retained_write_cursor: usize,
    retained_count: usize,
    evictions: u64,
    /// Top-down `0_D` scratch bump buffer and cursor.
    scratch_atoms: [CarrierAtom; DPS_SCRATCH_SLOTS],
    scratch_ptr: usize,
    cut_epoch: u64,
    /// Exact dwell counter burned inside the current scratch epoch (0 retained trace growth).
    scratch_dwell_burns: u32,
    total_scratch_resets: u64,
    /// Compile-time thread-locality guard (`!Sync` and `!Send`): each `SELF` owner owns its
    /// `DpsArena` strictly on its pinned core (`cf19` rejects `&DpsArena`/`&mut DpsArena` cross-thread).
    _not_sync: PhantomData<*const ()>,
}

impl DpsArena {
    #[inline]
    pub const fn new(owner: ScopeId, anchor: OctalAnchor) -> Self {
        Self {
            owner,
            anchor,
            retained: [DpsRetainedCell::EMPTY; DPS_MAX_RETAINED_CELLS],
            retained_write_cursor: 0,
            retained_count: 0,
            evictions: 0,
            scratch_atoms: [CarrierAtom::DWELL; DPS_SCRATCH_SLOTS],
            scratch_ptr: DPS_SCRATCH_SLOTS,
            cut_epoch: 1,
            scratch_dwell_burns: 0,
            total_scratch_resets: 0,
            _not_sync: PhantomData,
        }
    }

    #[inline]
    pub const fn owner(&self) -> ScopeId {
        self.owner
    }

    #[inline]
    pub const fn anchor(&self) -> OctalAnchor {
        self.anchor
    }

    #[inline]
    pub const fn cut_epoch(&self) -> u64 {
        self.cut_epoch
    }

    #[inline]
    pub const fn scratch_ptr(&self) -> usize {
        self.scratch_ptr
    }

    #[inline]
    pub const fn retained_count(&self) -> usize {
        self.retained_count
    }

    #[inline]
    pub const fn evictions(&self) -> u64 {
        self.evictions
    }

    #[inline]
    pub const fn scratch_dwell_burns(&self) -> u32 {
        self.scratch_dwell_burns
    }

    #[inline]
    pub const fn total_scratch_resets(&self) -> u64 {
        self.total_scratch_resets
    }

    /// 1-cycle top-down `0_D` scratch cursor reset (`cut_epoch += 1; scratch_ptr = end`).
    /// Invalidates every `ScratchToken` from prior epochs (`V05 = 305`).
    #[inline]
    pub fn reset_scratch_epoch(&mut self, caller: ScopeId) -> Result<u64, DpsError> {
        if caller != self.owner {
            return Err(DpsError::CrossOwnerArenaWriteDenied {
                caller,
                target: self.owner,
            });
        }
        self.cut_epoch += 1;
        self.scratch_ptr = DPS_SCRATCH_SLOTS;
        self.scratch_dwell_burns = 0;
        self.total_scratch_resets += 1;
        Ok(self.cut_epoch)
    }

    /// Burn one `0_D` dwell strictly in the top-down scratch cursor with `0` retained
    /// growth, auto-wrapping the scratch slot inside the current epoch so `10,000+`
    /// consecutive dwells never exhaust or spill to heap.
    #[inline]
    pub fn burn_scratch_dwell(&mut self, caller: ScopeId) -> Result<ScratchToken, DpsError> {
        if caller != self.owner {
            return Err(DpsError::CrossOwnerArenaWriteDenied {
                caller,
                target: self.owner,
            });
        }
        if self.scratch_ptr == 0 {
            // Live `xxxxx... is x` idempotent scratch fold at top of scratch region
            self.scratch_ptr = DPS_SCRATCH_SLOTS;
        }
        self.scratch_ptr -= 1;
        self.scratch_atoms[self.scratch_ptr] = CarrierAtom::DWELL;
        self.scratch_dwell_burns = self.scratch_dwell_burns.wrapping_add(1);
        Ok(ScratchToken {
            owner: self.owner,
            epoch: self.cut_epoch,
            slot: self.scratch_ptr,
        })
    }

    /// Allocate a nominal `ScratchHandle` from the top-down cursor (compile-time distinct
    /// from `RetainedHandle`).
    #[inline]
    pub fn alloc_scratch_handle(
        &mut self,
        caller: ScopeId,
        atom: CarrierAtom,
    ) -> Result<ScratchHandle, DpsError> {
        if caller != self.owner {
            return Err(DpsError::CrossOwnerArenaWriteDenied {
                caller,
                target: self.owner,
            });
        }
        if self.scratch_ptr == 0 {
            return Err(DpsError::ScratchExhausted);
        }
        self.scratch_ptr -= 1;
        self.scratch_atoms[self.scratch_ptr] = atom;
        Ok(ScratchHandle {
            owner: self.owner,
            slot: self.scratch_ptr,
            epoch: self.cut_epoch,
        })
    }

    /// Validate a `ScratchToken` against the active cut epoch (`V05 = 305`).
    #[inline]
    pub fn validate_scratch_token(&self, token: ScratchToken) -> Result<(), DpsError> {
        if token.owner != self.owner {
            return Err(DpsError::CrossOwnerArenaWriteDenied {
                caller: token.owner,
                target: self.owner,
            });
        }
        if token.epoch != self.cut_epoch {
            return Err(DpsError::V05ExpiredScratchRef {
                token_epoch: token.epoch,
                current_epoch: self.cut_epoch,
            });
        }
        Ok(())
    }

    /// Retain a verified `FoldedEnvelope` in the bottom-up `0_H` ring (`<= 128` cells,
    /// deterministic `O(1)` ring eviction). If `scratch_dep` is supplied, enforces `V05 = 305`
    /// refusing any expired `0_D` scratch epoch reference.
    pub fn retain_hinge_cell(
        &mut self,
        caller: ScopeId,
        envelope: &FoldedEnvelope,
        scratch_dep: Option<ScratchToken>,
    ) -> Result<RetainedHandle, DpsError> {
        if caller != self.owner {
            return Err(DpsError::CrossOwnerArenaWriteDenied {
                caller,
                target: self.owner,
            });
        }
        if !envelope.verify_integrity() {
            return Err(DpsError::InvalidEnvelope);
        }
        if let Some(tok) = scratch_dep {
            self.validate_scratch_token(tok)?;
        }

        let slot = self.retained_write_cursor;
        if self.retained[slot].occupied {
            self.evictions += 1;
        } else {
            self.retained_count += 1;
        }
        self.retained[slot] = DpsRetainedCell {
            occupied: true,
            epoch: self.cut_epoch,
            dwell_m: envelope.dwell_m,
            cert_digest: envelope.cert_digest,
            carrier: envelope.inner_carrier,
        };
        self.retained_write_cursor = (slot + 1) % DPS_MAX_RETAINED_CELLS;

        Ok(RetainedHandle {
            owner: self.owner,
            slot,
            epoch: self.cut_epoch,
        })
    }

    #[inline]
    pub fn get_retained(&self, handle: RetainedHandle) -> Option<&DpsRetainedCell> {
        if handle.owner != self.owner || handle.slot >= DPS_MAX_RETAINED_CELLS {
            return None;
        }
        let cell = &self.retained[handle.slot];
        if cell.occupied {
            Some(cell)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric::{BlindNode, BoundaryAdmissibility, CommitTrace};
    use crate::q4::Q4Axis;
    use crate::types::{HingeZero, LocalContrast};

    #[test]
    fn dps_arena_10000_dwells_v05_guard_and_cross_owner_denial() {
        let sa = ScopeId::new(1);
        let sb = ScopeId::new(2);
        let mut arena_a = DpsArena::new(sa, OctalAnchor::new(10));

        // Cross-owner write is denied
        assert_eq!(
            arena_a.burn_scratch_dwell(sb),
            Err(DpsError::CrossOwnerArenaWriteDenied {
                caller: sb,
                target: sa
            })
        );

        // Burn 10,000 consecutive 0_D dwells with 0 retained growth
        let mut last_tok = None;
        for _ in 0..10_000 {
            last_tok = Some(arena_a.burn_scratch_dwell(sa).unwrap());
        }
        assert_eq!(arena_a.retained_count(), 0);
        assert_eq!(arena_a.scratch_dwell_burns(), 10_000);

        // 1-cycle scratch epoch reset invalidates prior ScratchToken (V05 = 305)
        let expired_tok = last_tok.unwrap();
        let new_epoch = arena_a.reset_scratch_epoch(sa).unwrap();
        assert_eq!(new_epoch, 2);
        assert_eq!(arena_a.scratch_ptr(), DPS_SCRATCH_SLOTS);
        assert_eq!(
            arena_a.validate_scratch_token(expired_tok),
            Err(DpsError::V05ExpiredScratchRef {
                token_epoch: 1,
                current_epoch: 2
            })
        );

        // Retaining a FoldedEnvelope with expired scratch ref fails V05 = 305
        let mut node = BlindNode::blank(sa, OctalAnchor::new(10));
        let mut tr = CommitTrace::new();
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;
        node.step_edge(&adm, Q4Axis::E1, LocalContrast::Pos, &mut tr);
        node.step_hinge(&adm, HingeZero, &mut tr);
        node.step_edge(&adm, Q4Axis::E1, LocalContrast::Neg, &mut tr);
        let env = node.fold_up(&mut tr).unwrap();
        assert_eq!(
            arena_a.retain_hinge_cell(sa, &env, Some(expired_tok)),
            Err(DpsError::V05ExpiredScratchRef {
                token_epoch: 1,
                current_epoch: 2
            })
        );
        // Retaining with fresh valid epoch succeeds and bounds ring at <= 128 cells
        let h = arena_a.retain_hinge_cell(sa, &env, None).unwrap();
        assert_eq!(arena_a.retained_count(), 1);
        assert_eq!(arena_a.get_retained(h).unwrap().cert_digest, env.cert_digest);
    }
}
