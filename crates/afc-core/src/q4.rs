//! Q4 hypercube geometry, incoming E4 edge ancestry, and full 81-cell graded Q4 injectivity.

use crate::types::BoundaryRole;

/// Number of independent nested octave levels carried by `GradedQ4Route`.
pub const NESTED_OCTAVE_LEVELS: usize = 6;

/// The four Hamming-1 generators `E4 = {e1, e2, e3, e4}` of `Q4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Q4Axis {
    E1 = 0,
    E2 = 1,
    E3 = 2,
    E4 = 3,
}

impl Q4Axis {
    pub const ALL: [Self; 4] = [Self::E1, Self::E2, Self::E3, Self::E4];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }

    #[inline]
    pub const fn from_index(idx: u8) -> Option<Self> {
        match idx {
            0 => Some(Self::E1),
            1 => Some(Self::E2),
            2 => Some(Self::E3),
            3 => Some(Self::E4),
            _ => None,
        }
    }
}

/// Vertex on `Q4 = {0, 1}^4`. Distinct from `OctalAnchor`, `ScopeId`, and integer zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Q4Vertex(u8);

impl Q4Vertex {
    pub const ORIGIN: Self = Self(0);

    #[inline]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits < 16 {
            Some(Self(bits))
        } else {
            None
        }
    }

    #[inline]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Uniform deterministic Hamming-1 step along `axis`.
    #[inline]
    pub const fn step(self, axis: Q4Axis) -> Self {
        Self(self.0 ^ axis.bit())
    }

    #[inline]
    pub const fn hamming_weight(self) -> u8 {
        self.0.count_ones() as u8
    }

    #[inline]
    pub const fn hamming_distance(self, other: Self) -> u8 {
        (self.0 ^ other.0).count_ones() as u8
    }

    #[inline]
    pub const fn is_h1_adjacent(self, other: Self) -> bool {
        self.hamming_distance(other) == 1
    }

    /// Local relational role relative to `ORIGIN` (`0000`).
    #[inline]
    pub const fn role_from_origin(self) -> BoundaryRole {
        match self.hamming_weight() {
            0 => BoundaryRole::SelfRole,
            1 => BoundaryRole::BetweenH1,
            _ => BoundaryRole::NotSelf,
        }
    }
}

/// Incoming `E4` edge ancestry preserving the 64-state directed `(vertex, e_in)` fiber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IncomingEdge {
    Root,
    Axis(Q4Axis),
}

impl IncomingEdge {
    #[inline]
    pub const fn axis(self) -> Option<Q4Axis> {
        match self {
            Self::Root => None,
            Self::Axis(a) => Some(a),
        }
    }
}

/// Directed `Q4` state `(vertex, incoming_axis)` spanning `16 * 4 = 64` states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirectedQ4State {
    pub vertex: Q4Vertex,
    pub incoming: Q4Axis,
}

impl DirectedQ4State {
    #[inline]
    pub const fn new(vertex: Q4Vertex, incoming: Q4Axis) -> Self {
        Self { vertex, incoming }
    }

    #[inline]
    pub const fn index(self) -> usize {
        (self.vertex.bits() as usize) * 4 + self.incoming.index()
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx >= 64 {
            return None;
        }
        let v = (idx / 4) as u8;
        let a = (idx % 4) as u8;
        match (Q4Vertex::from_bits(v), Q4Axis::from_index(a)) {
            (Some(vertex), Some(incoming)) => Some(Self { vertex, incoming }),
            _ => None,
        }
    }

    /// Deterministic non-backtracking `E4` continuations (`edge != incoming`).
    #[inline]
    pub const fn non_backtracking_successors(self) -> [Self; 3] {
        let mut out = [self; 3];
        let mut slot = 0usize;
        let mut idx = 0u8;
        while idx < 4 {
            let axis = match idx {
                0 => Q4Axis::E1,
                1 => Q4Axis::E2,
                2 => Q4Axis::E3,
                _ => Q4Axis::E4,
            };
            if axis.index() != self.incoming.index() {
                out[slot] = Self {
                    vertex: self.vertex.step(axis),
                    incoming: axis,
                };
                slot += 1;
            }
            idx += 1;
        }
        out
    }
}

/// Active octave rank metadata (`0..=7`), stored separately from graded payload bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OctaveRank(u8);

impl OctaveRank {
    #[inline]
    pub const fn new(rank: u8) -> Option<Self> {
        if rank < 8 {
            Some(Self(rank))
        } else {
            None
        }
    }

    #[inline]
    pub const fn value(self) -> u8 {
        self.0
    }
}

/// Per-axis ternary state of a graded `Q4` cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AxisState {
    Zero = 0,
    One = 1,
    Free = 2,
}

impl AxisState {
    #[inline]
    pub const fn from_trit(t: u8) -> Option<Self> {
        match t {
            0 => Some(Self::Zero),
            1 => Some(Self::One),
            2 => Some(Self::Free),
            _ => None,
        }
    }

    #[inline]
    pub const fn to_trit(self) -> u8 {
        self as u8
    }

    /// Two-bit representation preserving exact ternary identity without aliasing.
    #[inline]
    pub const fn to_two_bits(self) -> u8 {
        match self {
            Self::Zero => 0b00,
            Self::One => 0b01,
            Self::Free => 0b11,
        }
    }

    #[inline]
    pub const fn from_two_bits(bits: u8) -> Option<Self> {
        match bits {
            0b00 => Some(Self::Zero),
            0b01 => Some(Self::One),
            0b11 => Some(Self::Free),
            _ => None,
        }
    }
}

/// Full graded `Q4` cell spanning all `3^4 = 81` non-collapsing cells.
///
/// Grade counts: `[16, 32, 24, 8, 1]`, total `81`, Euler sum `1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GradedQ4Cell([AxisState; 4]);

impl GradedQ4Cell {
    pub const ORIGIN_VERTEX: Self = Self([
        AxisState::Zero,
        AxisState::Zero,
        AxisState::Zero,
        AxisState::Zero,
    ]);

    #[inline]
    pub const fn new(axes: [AxisState; 4]) -> Self {
        Self(axes)
    }

    #[inline]
    pub const fn axes(self) -> [AxisState; 4] {
        self.0
    }

    /// Exact bijection from `0..81` into `GradedQ4Cell`.
    #[inline]
    pub const fn from_code(mut code: u8) -> Option<Self> {
        if code >= 81 {
            return None;
        }
        let mut axes = [AxisState::Zero; 4];
        let mut i = 0;
        while i < 4 {
            axes[i] = match code % 3 {
                0 => AxisState::Zero,
                1 => AxisState::One,
                _ => AxisState::Free,
            };
            code /= 3;
            i += 1;
        }
        Some(Self(axes))
    }

    /// Exact inverse bijection `GradedQ4Cell -> 0..81`.
    #[inline]
    pub const fn to_code(self) -> u8 {
        self.0[0].to_trit()
            + 3 * self.0[1].to_trit()
            + 9 * self.0[2].to_trit()
            + 27 * self.0[3].to_trit()
    }

    /// Number of free (`0_H`) axes (`0..=4`).
    #[inline]
    pub const fn grade(self) -> u8 {
        let mut g = 0u8;
        let mut i = 0;
        while i < 4 {
            if matches!(self.0[i], AxisState::Free) {
                g += 1;
            }
            i += 1;
        }
        g
    }

    /// Exact 4-bit mask identifying which axes are free.
    #[inline]
    pub const fn free_axis_mask(self) -> u8 {
        let mut mask = 0u8;
        let mut i = 0;
        while i < 4 {
            if matches!(self.0[i], AxisState::Free) {
                mask |= 1u8 << i;
            }
            i += 1;
        }
        mask
    }

    /// Lower corner vertex (treating `Free` axes as `0`).
    #[inline]
    pub const fn anchor_vertex(self) -> Q4Vertex {
        let mut bits = 0u8;
        let mut i = 0;
        while i < 4 {
            if matches!(self.0[i], AxisState::One) {
                bits |= 1u8 << i;
            }
            i += 1;
        }
        Q4Vertex(bits)
    }

    /// Lossless 8-bit encoding (2 bits per axis) for direct 48-bit 6-level packing.
    #[inline]
    pub const fn encode_u8(self) -> u8 {
        self.0[0].to_two_bits()
            | (self.0[1].to_two_bits() << 2)
            | (self.0[2].to_two_bits() << 4)
            | (self.0[3].to_two_bits() << 6)
    }

    #[inline]
    pub const fn decode_u8(raw: u8) -> Option<Self> {
        let a0 = match AxisState::from_two_bits(raw & 0b11) {
            Some(v) => v,
            None => return None,
        };
        let a1 = match AxisState::from_two_bits((raw >> 2) & 0b11) {
            Some(v) => v,
            None => return None,
        };
        let a2 = match AxisState::from_two_bits((raw >> 4) & 0b11) {
            Some(v) => v,
            None => return None,
        };
        let a3 = match AxisState::from_two_bits((raw >> 6) & 0b11) {
            Some(v) => v,
            None => return None,
        };
        Some(Self([a0, a1, a2, a3]))
    }
}

/// Six independent nested graded `Q4` levels with full 48-bit injective payload
/// plus separately bound rank, incoming `E4` ancestry, and boundary role.
///
/// Retires non-injective 24-bit (`6 * 4`) vertex packing: `81^6 = 282,429,536,481`
/// requires at least 39 payload bits (encoded directly in 48 bits at 2 bits/axis,
/// or equivalently as exact base-81 integer in 39 bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GradedQ4Route {
    pub levels: [GradedQ4Cell; NESTED_OCTAVE_LEVELS],
    pub rank: OctaveRank,
    pub incoming: IncomingEdge,
    pub role: BoundaryRole,
}

impl GradedQ4Route {
    pub const PAYLOAD_BITS_DIRECT: u32 = 48;
    pub const PAYLOAD_BITS_MIN_ENTROPY: u32 = 39;

    #[inline]
    pub const fn new(
        levels: [GradedQ4Cell; NESTED_OCTAVE_LEVELS],
        rank: OctaveRank,
        incoming: IncomingEdge,
        role: BoundaryRole,
    ) -> Self {
        Self {
            levels,
            rank,
            incoming,
            role,
        }
    }

    /// Direct 48-bit injective payload encoding (`6 * 8` bits, zero metadata overlap).
    #[inline]
    pub const fn encode_payload_u48(&self) -> u64 {
        let mut acc = 0u64;
        let mut i = 0;
        while i < NESTED_OCTAVE_LEVELS {
            acc |= (self.levels[i].encode_u8() as u64) << (8 * i);
            i += 1;
        }
        acc
    }

    /// Exact inverse of `encode_payload_u48`, rejecting invalid bit patterns or high bits.
    #[inline]
    pub const fn decode_payload_u48(
        payload: u64,
        rank: OctaveRank,
        incoming: IncomingEdge,
        role: BoundaryRole,
    ) -> Option<Self> {
        if (payload >> 48) != 0 {
            return None;
        }
        let mut levels = [GradedQ4Cell::ORIGIN_VERTEX; NESTED_OCTAVE_LEVELS];
        let mut i = 0;
        while i < NESTED_OCTAVE_LEVELS {
            let byte = ((payload >> (8 * i)) & 0xFF) as u8;
            match GradedQ4Cell::decode_u8(byte) {
                Some(cell) => levels[i] = cell,
                None => return None,
            }
            i += 1;
        }
        Some(Self {
            levels,
            rank,
            incoming,
            role,
        })
    }

    /// Exact minimum-entropy 39-bit base-81 injective payload (`0..81^6`).
    #[inline]
    pub const fn encode_payload_base81(&self) -> u64 {
        let mut acc = 0u64;
        let mut mul = 1u64;
        let mut i = 0;
        while i < NESTED_OCTAVE_LEVELS {
            acc += (self.levels[i].to_code() as u64) * mul;
            mul *= 81;
            i += 1;
        }
        acc
    }

    /// Exact inverse of `encode_payload_base81`.
    #[inline]
    pub const fn decode_payload_base81(
        mut payload: u64,
        rank: OctaveRank,
        incoming: IncomingEdge,
        role: BoundaryRole,
    ) -> Option<Self> {
        // 81^6 = 282_429_536_481 < 2^39
        if payload >= 282_429_536_481u64 {
            return None;
        }
        let mut levels = [GradedQ4Cell::ORIGIN_VERTEX; NESTED_OCTAVE_LEVELS];
        let mut i = 0;
        while i < NESTED_OCTAVE_LEVELS {
            let code = (payload % 81) as u8;
            match GradedQ4Cell::from_code(code) {
                Some(cell) => levels[i] = cell,
                None => return None,
            }
            payload /= 81;
            i += 1;
        }
        Some(Self {
            levels,
            rank,
            incoming,
            role,
        })
    }
}
