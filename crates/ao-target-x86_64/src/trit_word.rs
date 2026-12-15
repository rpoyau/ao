//! Locked 2-bit trit 64-bit register word lowering & 6-op ANDN+POPCNT read-only ledger counts.
//!
//! Locked Stratum-2 encoding (strictly below `BETWEEN`):
//! - `00` = `0_D` (dwell)
//! - `01` = `+1` (`LocalContrast::Pos`)
//! - `10` = `-1` (`LocalContrast::Neg`)
//! - `11` = `0_H` (`FibreZero::Hinge`)
//!
//! Up to `31` ordered payload lanes live in bits `[61:0]` on `M_LO_31 = 0x1555_5555_5555_5555`,
//! leaving bits `[63:62]` reserved for rank-0 register tags.

use afc_core::{CarrierAtom, CarrierCounts, FibreZero, LocalContrast, OrderedCarrier};

/// Odd-lane mask selecting bit 0 of each of the 31 2-bit payload lanes (`[61:0]`).
pub const M_LO_31: u64 = 0x1555_5555_5555_5555;

/// High-bit mask selecting bit 1 of each of the 31 2-bit payload lanes (`[61:0]`).
pub const M_HI_31: u64 = 0x2AAA_AAAA_AAAA_AAAA;

/// Maximum ordered 2-bit trit payload lanes per rank-0 64-bit register word.
pub const TRIT_LANES_MAX: usize = 31;

/// Nominal 64-bit register word holding up to 31 ordered 2-bit trit lanes.
/// Distinct from raw `u64` at compile time (`E0308`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TritRegisterWord {
    word: u64,
    len: u8,
}

/// Compile-time helper proving raw `u64` cannot coerce into `TritRegisterWord` (`E0308`).
#[inline]
pub const fn require_trit_word(w: TritRegisterWord) -> TritRegisterWord {
    w
}

impl TritRegisterWord {
    pub const EMPTY: Self = Self { word: 0, len: 0 };

    #[inline]
    pub const fn raw_word(self) -> u64 {
        self.word
    }

    #[inline]
    pub const fn from_raw_masked(raw: u64, len: u8) -> Self {
        Self {
            word: raw & 0x3FFF_FFFF_FFFF_FFFF,
            len: if len > 31 { 31 } else { len },
        }
    }

    #[inline]
    pub const fn len(self) -> usize {
        self.len as usize
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// Encode an `OrderedCarrier` (`len <= 31`) into locked 2-bit ordered lanes.
    ///
    /// Preserves exact lane order: `(+1 | 0_H | -1) != (-1 | 0_H | +1)`.
    pub fn encode_ordered_carrier(carrier: &OrderedCarrier) -> Option<Self> {
        let sl = carrier.as_slice();
        if sl.len() > TRIT_LANES_MAX {
            return None;
        }
        let mut word = 0u64;
        for (idx, &atom) in sl.iter().enumerate() {
            let bits: u64 = match atom {
                CarrierAtom::Zero(FibreZero::Dwell) => 0b00,
                CarrierAtom::Contrast(LocalContrast::Pos) => 0b01,
                CarrierAtom::Contrast(LocalContrast::Neg) => 0b10,
                CarrierAtom::Zero(FibreZero::Hinge) => 0b11,
            };
            word |= bits << (idx * 2);
        }
        Some(Self {
            word,
            len: sl.len() as u8,
        })
    }

    /// Losslessly decode back to the exact ordered `OrderedCarrier`.
    pub fn decode_ordered_carrier(self) -> OrderedCarrier {
        let mut out = OrderedCarrier::empty();
        for idx in 0..(self.len as usize) {
            let bits = (self.word >> (idx * 2)) & 0b11;
            let atom = match bits {
                0b00 => CarrierAtom::DWELL,
                0b01 => CarrierAtom::POS,
                0b10 => CarrierAtom::NEG,
                _ => CarrierAtom::HINGE,
            };
            out.push(atom);
        }
        out
    }

    /// 6-op branchless `ANDN + POPCNT` read-only ledger counts (`N_plus`, `N_minus`, `N_0H`, `N_0D`).
    ///
    /// Strictly read-only: never mutates lane order and exposes zero constructor back to
    /// `OrderedCarrier`.
    #[inline]
    pub const fn read_only_ledger_counts(self) -> CarrierCounts {
        let lo = self.word & M_LO_31;
        let hi = (self.word >> 1) & M_LO_31;
        let pos_lanes = (!hi) & lo;
        let neg_lanes = (!lo) & hi;
        let hinge_lanes = lo & hi;
        let plus = pos_lanes.count_ones() as u16;
        let minus = neg_lanes.count_ones() as u16;
        let hinge = hinge_lanes.count_ones() as u16;
        let dwell = (self.len as u16).saturating_sub(plus + minus + hinge);
        CarrierCounts {
            plus,
            minus,
            hinge,
            dwell,
        }
    }

    /// Pack `(plus, minus, hinge)` into the exact 64-bit register layout returned by
    /// `TritLedgerRxKernel::call`: `plus | (minus << 16) | (hinge << 32)`.
    #[inline]
    pub const fn pack_popcnt_triad(counts: CarrierCounts) -> u64 {
        (counts.plus as u64) | ((counts.minus as u64) << 16) | ((counts.hinge as u64) << 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_trit_word_preserves_order_and_matches_popcnt_ledger() {
        let fwd = OrderedCarrier::from_slice(&[
            CarrierAtom::POS,
            CarrierAtom::HINGE,
            CarrierAtom::NEG,
        ])
        .unwrap();
        let rev = OrderedCarrier::from_slice(&[
            CarrierAtom::NEG,
            CarrierAtom::HINGE,
            CarrierAtom::POS,
        ])
        .unwrap();

        let w_fwd = TritRegisterWord::encode_ordered_carrier(&fwd).unwrap();
        let w_rev = TritRegisterWord::encode_ordered_carrier(&rev).unwrap();
        assert_ne!(w_fwd.raw_word(), w_rev.raw_word());
        assert_eq!(w_fwd.decode_ordered_carrier(), fwd);
        assert_eq!(w_rev.decode_ordered_carrier(), rev);
        assert_eq!(w_fwd.read_only_ledger_counts(), fwd.ledger_counts());
        assert_eq!(w_rev.read_only_ledger_counts(), rev.ledger_counts());
    }
}
