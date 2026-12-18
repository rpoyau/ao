//! Ordered hinge-framed carriers and read-only ledger counts.
//!
//! Strictly preserves element order and structural hinge framing:
//! `(+1 | 0_H | -1) != (-1 | 0_H | +1)` and
//! `(+1 | 0_H | -1 +1) != (+1 -1 | 0_H | +1)`.
//!
//! `CarrierCounts` is strictly a read-only projection and provides NO
//! reconstruction path back to `OrderedCarrier`.

use crate::types::{FibreZero, LocalContrast};

/// Fixed `#![no_std]` stack capacity for ordered hinge-framed carriers.
pub const MAX_CARRIER_LEN: usize = 64;

/// Opaque references into a caller-owned relation arena. Only the all-zero tuple
/// is unbound. The core never dereferences handles or makes a routing decision
/// from them. Parent fingerprints cannot replace the caller's exact links.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RelationBinding {
    pub arena: u64,
    pub site: u32,
    pub root: u64,
    pub parents: u64,
}

impl RelationBinding {
    pub const UNBOUND: Self = Self {
        arena: 0,
        site: 0,
        root: 0,
        parents: 0,
    };

    #[inline]
    pub const fn is_bound(self) -> bool {
        self.arena != 0 || self.site != 0 || self.root != 0 || self.parents != 0
    }

    /// An in-flight envelope may predate later receipts at its sender.
    #[inline]
    pub(crate) fn same_source(self, other: Self) -> bool {
        self.is_bound() == other.is_bound()
            && self.arena == other.arena
            && self.site == other.site
            && self.root == other.root
    }
}

#[inline]
pub(crate) const fn mix_u64(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x100000001b3)
}

/// Atomic element inside an ordered carrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CarrierAtom {
    Contrast(LocalContrast),
    Zero(FibreZero),
}

impl CarrierAtom {
    pub const POS: Self = Self::Contrast(LocalContrast::Pos);
    pub const NEG: Self = Self::Contrast(LocalContrast::Neg);
    pub const HINGE: Self = Self::Zero(FibreZero::Hinge);
    pub const DWELL: Self = Self::Zero(FibreZero::Dwell);

    #[inline]
    pub const fn mirror(self) -> Self {
        match self {
            Self::Contrast(c) => Self::Contrast(c.mirror()),
            Self::Zero(z) => Self::Zero(z),
        }
    }
}

/// Strictly read-only ledger summary of a carrier.
///
/// By firewall construction, `CarrierCounts` cannot be converted back into an
/// `OrderedCarrier`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CarrierCounts {
    pub plus: u16,
    pub minus: u16,
    pub hinge: u16,
    pub dwell: u16,
}

impl CarrierCounts {
    #[inline]
    pub const fn net_balance(self) -> i32 {
        (self.plus as i32) - (self.minus as i32)
    }

    #[inline]
    pub const fn active_total(self) -> u16 {
        self.plus + self.minus
    }
}

/// Ordered, hinge-framed carrier preserving exact sequence and framing.
#[derive(Debug, Clone, Copy)]
pub struct OrderedCarrier {
    atoms: [CarrierAtom; MAX_CARRIER_LEN],
    len: usize,
    binding: RelationBinding,
    /// Immutable source data. Never used to select a cut or a destination.
    terms: Option<[u128; 3]>,
    /// Ordered commitment to the original local cuts, including axes and
    /// collapsed dwell multiplicities. Rolls forward across buffer clears.
    history: u64,
}

impl PartialEq for OrderedCarrier {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len
            || self.binding != other.binding
            || self.terms != other.terms
            || self.history != other.history
        {
            return false;
        }
        let mut i = 0;
        while i < self.len {
            if self.atoms[i] != other.atoms[i] {
                return false;
            }
            i += 1;
        }
        true
    }
}

impl Eq for OrderedCarrier {}

impl OrderedCarrier {
    #[inline]
    pub const fn empty() -> Self {
        Self::bound_empty(RelationBinding::UNBOUND, None)
    }

    #[inline]
    pub(crate) const fn bound_empty(binding: RelationBinding, terms: Option<[u128; 3]>) -> Self {
        Self {
            atoms: [CarrierAtom::DWELL; MAX_CARRIER_LEN],
            len: 0,
            binding,
            terms,
            history: 0,
        }
    }

    #[inline]
    pub const fn binding(&self) -> RelationBinding {
        self.binding
    }

    /// Exact opaque source words. An explicit all-zero tuple is still present.
    #[inline]
    pub const fn terms(&self) -> Option<[u128; 3]> {
        self.terms
    }

    /// An opaque payload fixes the source scope even without an arena handle.
    #[inline]
    pub(crate) const fn is_scoped(&self) -> bool {
        self.binding.is_bound() || self.terms.is_some()
    }

    /// Keep the provenance of the original commits on a derived carrier.
    #[inline]
    fn empty_like(&self) -> Self {
        Self {
            history: self.history,
            ..Self::bound_empty(self.binding, self.terms)
        }
    }

    #[inline]
    pub(crate) fn bind_digest(&self, mut h: u64) -> u64 {
        if self.binding.is_bound() {
            h = mix_u64(h, u64::from_le_bytes(*b"AO-BIND1"));
            h = mix_u64(h, self.binding.arena);
            h = mix_u64(h, u64::from(self.binding.site));
            h = mix_u64(h, self.binding.root);
            h = mix_u64(h, self.binding.parents);
            h = mix_u64(h, self.history);
        }
        self.bind_terms(h)
    }

    /// Absence leaves all legacy fingerprints identical. Integrity here is
    /// structural only. Sender and exposure checks compare the words exactly.
    #[inline]
    pub(crate) fn bind_terms(&self, mut h: u64) -> u64 {
        if let Some(terms) = self.terms {
            h = mix_u64(h, u64::from_le_bytes(*b"AO-TERM1"));
            for word in terms {
                h = mix_u64(h.rotate_left(19), word as u64);
                h = mix_u64(h.rotate_left(19), (word >> 64) as u64);
            }
        }
        h
    }

    #[inline]
    pub(crate) fn commit_word(&mut self, cut: i64, tag: u64, word: u64) {
        if self.binding.is_bound() {
            let h = mix_u64(self.history.rotate_left(19), cut as u64);
            self.history = mix_u64(mix_u64(h, tag), word);
        }
    }

    /// Called once per successful bound reception, after reserving its cut.
    #[inline]
    pub(crate) fn commit_parent(&mut self, cut: i64, digest: u64) {
        let h = mix_u64(
            self.binding.parents.rotate_left(23),
            u64::from_le_bytes(*b"AO-PAR01"),
        );
        // Reserve zero for no receipts. These are non-cryptographic fingerprints.
        self.binding.parents = mix_u64(h, digest).max(1);
        // The ordered parent stream carries the envelope once. Only its
        // position belongs in the local timeline. Feeding the same value
        // through both XOR lanes erased sign ancestry on long shell chains.
        self.commit_word(cut, u64::from_le_bytes(*b"AO-RECV1"), 0);
    }

    #[inline]
    pub fn from_slice(src: &[CarrierAtom]) -> Option<Self> {
        if src.len() > MAX_CARRIER_LEN {
            return None;
        }
        let mut out = Self::empty();
        let mut i = 0;
        while i < src.len() {
            out.atoms[i] = src[i];
            i += 1;
        }
        out.len = src.len();
        Some(out)
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// O(1) in-place reset (1 store, zero stack memset).
    #[inline]
    pub fn clear_in_place(&mut self) {
        self.len = 0;
    }

    /// A full node reset begins a new run. A working rollover only clears atoms.
    #[inline]
    pub(crate) fn reset_in_place(&mut self, initial_parents: u64) {
        self.clear_in_place();
        self.binding.parents = initial_parents;
        self.history = 0;
    }

    #[inline]
    pub fn as_slice(&self) -> &[CarrierAtom] {
        &self.atoms[..self.len]
    }

    #[inline]
    pub fn push(&mut self, atom: CarrierAtom) -> bool {
        if self.len >= MAX_CARRIER_LEN {
            return false;
        }
        self.atoms[self.len] = atom;
        self.len += 1;
        true
    }

    /// Exact mirror involution preserving hinge and dwell positions.
    #[inline]
    pub fn mirror(&self) -> Self {
        let mut out = self.empty_like();
        let mut i = 0;
        while i < self.len {
            out.atoms[i] = self.atoms[i].mirror();
            i += 1;
        }
        out.len = self.len;
        out
    }

    /// Live `xxxxx... is x` dwell reduction: collapses consecutive runs of
    /// identical `0_D` dwell atoms into a single `0_D` while preserving every
    /// contrast ordering and every structural `0_H` hinge boundary.
    #[inline]
    pub fn reduce_dwell_runs(&self) -> Self {
        let mut out = self.empty_like();
        let mut prev_was_dwell = false;
        let mut i = 0;
        while i < self.len {
            let atom = self.atoms[i];
            let is_dwell = matches!(atom, CarrierAtom::Zero(FibreZero::Dwell));
            if !(is_dwell && prev_was_dwell) {
                out.atoms[out.len] = atom;
                out.len += 1;
            }
            prev_was_dwell = is_dwell;
            i += 1;
        }
        out
    }

    /// Live `xxxxx... is x` full idempotent run collapse on consecutive identical
    /// contrast or dwell atoms while keeping every `0_H` structural hinge intact.
    #[inline]
    pub fn reduce_adjacent_repeats(&self) -> Self {
        let mut out = self.empty_like();
        let mut i = 0;
        while i < self.len {
            let atom = self.atoms[i];
            let skip = out.len > 0
                && !matches!(atom, CarrierAtom::Zero(FibreZero::Hinge))
                && out.atoms[out.len - 1] == atom;
            if !skip {
                out.atoms[out.len] = atom;
                out.len += 1;
            }
            i += 1;
        }
        out
    }

    /// Split strictly across the first proven structural hinge (`0_H`), returning
    /// `(left_branch, right_branch)` in original order without consulting counts.
    #[inline]
    pub fn split_at_first_hinge(&self) -> Option<(Self, Self)> {
        let mut i = 0;
        while i < self.len {
            if matches!(self.atoms[i], CarrierAtom::Zero(FibreZero::Hinge)) {
                let mut left = self.empty_like();
                left.len = i;
                left.atoms[..i].copy_from_slice(&self.atoms[..i]);
                let mut right = self.empty_like();
                right.len = self.len - i - 1;
                right.atoms[..right.len].copy_from_slice(&self.atoms[i + 1..self.len]);
                return Some((left, right));
            }
            i += 1;
        }
        None
    }

    /// Read-only ledger count projection. Never reconstructs an `OrderedCarrier`.
    #[inline]
    pub const fn ledger_counts(&self) -> CarrierCounts {
        let mut plus = 0u16;
        let mut minus = 0u16;
        let mut hinge = 0u16;
        let mut dwell = 0u16;
        let mut i = 0;
        while i < self.len {
            match self.atoms[i] {
                CarrierAtom::Contrast(LocalContrast::Pos) => plus += 1,
                CarrierAtom::Contrast(LocalContrast::Neg) => minus += 1,
                CarrierAtom::Zero(FibreZero::Hinge) => hinge += 1,
                CarrierAtom::Zero(FibreZero::Dwell) => dwell += 1,
            }
            i += 1;
        }
        CarrierCounts {
            plus,
            minus,
            hinge,
            dwell,
        }
    }
}

/// Compile-time helper proving `CarrierCounts` cannot coerce into or construct `OrderedCarrier` (`E0308`).
#[inline]
pub const fn require_ordered_carrier(c: OrderedCarrier) -> OrderedCarrier {
    c
}
