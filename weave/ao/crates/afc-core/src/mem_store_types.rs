//! Pure Relational Above-`BETWEEN` Multi-Beat Memory & Slower-Beat Store Types
//! (`afc-core`, `#![no_std]`, `#![forbid(unsafe_code)]`, zero `alloc`, zero floats).
//!
//! STRICT REPRESENTATION-BLIND FIREWALL:
//! Above `BETWEEN`, `a|Omega` handles strictly relational constructs:
//! - Linear non-`Copy` `MemExtentToken<const SCOPE: u16>` handles (`cf18` -> `E0382`)
//! - Relational `StoreBeatEnvelope` carriers (`Fold↑` / `.t3b` lineages, `cf20` -> `E0308`)
//! - Relational `BetweenMemPort` and `BetweenStorePort` traits with admissibility valves (`0`/`1`).

use crate::carrier::OrderedCarrier;
use crate::fabric::FoldedEnvelope;
use crate::types::ScopeId;

/// Linear single-use handle representing one mounted memory extent negotiated across
/// `/between/mem`. Strictly non-`Copy` and non-`Clone`: double-return or use-after-return
/// fails at compile time (`E0382`, `cf18_mem_extent_double_return`).
#[derive(Debug, PartialEq, Eq)]
pub struct MemExtentToken<const SCOPE: u16> {
    extent_id: u64,
    cell_capacity: u32,
    generation: u64,
}

impl<const SCOPE: u16> MemExtentToken<SCOPE> {
    /// Mint a linear extent token strictly from a quarantined `/between/mem` adapter.
    #[inline]
    pub const fn mint_for_between_adapter(
        extent_id: u64,
        cell_capacity: u32,
        generation: u64,
    ) -> Self {
        Self {
            extent_id,
            cell_capacity,
            generation,
        }
    }

    #[inline]
    pub const fn extent_id(&self) -> u64 {
        self.extent_id
    }

    #[inline]
    pub const fn cell_capacity(&self) -> u32 {
        self.cell_capacity
    }

    #[inline]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Consume this linear handle on return across `/between/mem` (`self` is moved).
    #[inline]
    pub const fn consume_for_return(self) -> (u64, u32, u64) {
        (self.extent_id, self.cell_capacity, self.generation)
    }
}

/// Compile-time linear move helper enforcing single-use `MemExtentToken` return (`cf18` -> `E0382`).
#[inline]
pub const fn return_mem_extent_token<const SCOPE: u16>(tok: MemExtentToken<SCOPE>) -> u64 {
    tok.consume_for_return().0
}

/// Pure relational slower-beat carrier crossing `/between/store`.
///
/// Carries strictly committed `Fold↑` / `.t3b` relational lineage, ordered hinge-framed carrier,
/// dwell parity witness, and cool-down residency beats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreBeatEnvelope {
    pub scope: ScopeId,
    pub lineage_digest: u64,
    pub fold_generation: u64,
    pub dwell_m: u32,
    pub residency_beats: u32,
    pub carrier: OrderedCarrier,
    pub cert_digest: u64,
}

impl StoreBeatEnvelope {
    /// Compute deterministic structural integrity digest over relational fields.
    #[inline]
    pub fn compute_digest(
        scope: ScopeId,
        lineage_digest: u64,
        fold_generation: u64,
        dwell_m: u32,
        carrier: &OrderedCarrier,
    ) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        h ^= scope.raw() as u64;
        h = h.wrapping_mul(0x100000001b3);
        h ^= lineage_digest;
        h = h.wrapping_mul(0x100000001b3);
        h ^= fold_generation;
        h = h.wrapping_mul(0x100000001b3);
        h ^= dwell_m as u64;
        h = h.wrapping_mul(0x100000001b3);
        let slice = carrier.as_slice();
        let mut i = 0;
        while i < slice.len() {
            let code: u64 = match slice[i] {
                crate::carrier::CarrierAtom::Contrast(crate::types::LocalContrast::Pos) => 1,
                crate::carrier::CarrierAtom::Contrast(crate::types::LocalContrast::Neg) => 2,
                crate::carrier::CarrierAtom::Zero(crate::types::FibreZero::Hinge) => 3,
                crate::carrier::CarrierAtom::Zero(crate::types::FibreZero::Dwell) => 4,
            };
            h ^= code;
            h = h.wrapping_mul(0x100000001b3);
            i += 1;
        }
        carrier.bind_terms(h)
    }

    /// Construct a verified relational `StoreBeatEnvelope` from a `FoldedEnvelope`.
    pub fn from_folded(
        scope: ScopeId,
        env: &FoldedEnvelope,
        fold_generation: u64,
        residency_beats: u32,
    ) -> Option<Self> {
        if !env.verify_integrity() {
            return None;
        }
        let lineage_digest = env.cert_digest ^ fold_generation.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let cert_digest = Self::compute_digest(
            scope,
            lineage_digest,
            fold_generation,
            env.dwell_m,
            &env.inner_carrier,
        );
        Some(Self {
            scope,
            lineage_digest,
            fold_generation,
            dwell_m: env.dwell_m,
            residency_beats,
            carrier: env.inner_carrier,
            cert_digest,
        })
    }

    #[inline]
    pub fn verify_integrity(&self) -> bool {
        let expected = Self::compute_digest(
            self.scope,
            self.lineage_digest,
            self.fold_generation,
            self.dwell_m,
            &self.carrier,
        );
        self.cert_digest == expected
    }

    /// Lossless `Expose↓` recovery of the inner ordered hinge-framed carrier.
    #[inline]
    pub fn expose_carrier(&self) -> Option<OrderedCarrier> {
        if self.verify_integrity() {
            Some(self.carrier)
        } else {
            None
        }
    }
}

/// Compile-time relational firewall gate requiring strictly a `StoreBeatEnvelope` (`cf20` -> `E0308`).
#[inline]
pub fn accept_relational_store_envelope(env: StoreBeatEnvelope) -> u64 {
    env.cert_digest
}

/// Fail-closed relational errors for `/between/mem` and `/ctl/mem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemControlError {
    CtlAdmissibilityClosed,
    ExtentCapReached,
    UnknownExtent,
    InvalidScope,
}

/// Fail-closed relational errors for `/between/store` and `/ctl/store`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreControlError {
    CtlAdmissibilityClosed,
    InvalidEnvelope,
    LineageNotFound,
    WriteBudgetExhausted,
}

/// Relational acknowledgment returned from `/between/store` spill (zero physical units).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreSpillAck {
    pub lineage_digest: u64,
    pub beat_lag_rho_d: i64,
    pub coalesced_pending: bool,
}

/// Representation-blind relational boundary port for `/between/mem` + `/ctl/mem`.
pub trait BetweenMemPort<const SCOPE: u16> {
    fn ctl_adm(&self) -> u8;
    fn set_ctl_adm(&mut self, adm: u8);
    fn request_extent(&mut self, cell_capacity: u32) -> Result<MemExtentToken<SCOPE>, MemControlError>;
    fn return_extent(&mut self, token: MemExtentToken<SCOPE>) -> Result<(), MemControlError>;
    fn active_extent_count(&self) -> usize;
}

/// Representation-blind relational boundary port for `/between/store` + `/ctl/store`.
pub trait BetweenStorePort {
    fn ctl_adm(&self) -> u8;
    fn set_ctl_adm(&mut self, adm: u8);
    fn spill_envelope(&mut self, env: StoreBeatEnvelope) -> Result<StoreSpillAck, StoreControlError>;
    fn recall_envelope(&mut self, lineage_digest: u64) -> Result<StoreBeatEnvelope, StoreControlError>;
    fn mark_drained(&mut self, lineage_digest: u64) -> bool;
    fn flush_coalesced_batch(&mut self) -> u64;
}
