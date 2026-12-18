//! Compile-time separated primitive types for Stratum 0.
//!
//! `Null`, `HingeZero` (`0_H`), `DwellZero` (`0_D`), `Q4Vertex`,
//! `OctalAnchor`, `ScopeId`, `ClosedWindow`, and `HalfOpenWindow` are distinct
//! nominal types with no implicit coercion to each other or to integer zero.

/// Absence of node structure (`Null` / `N`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Null;

/// Structural hinge zero (`0_H`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HingeZero;

/// Additional dwell zero (`0_D`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DwellZero;

/// Typed fibre zero separating structural hinge (`0_H`) from dwell (`0_D`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FibreZero {
    Hinge,
    Dwell,
}

impl From<HingeZero> for FibreZero {
    #[inline]
    fn from(_: HingeZero) -> Self {
        Self::Hinge
    }
}

impl From<DwellZero> for FibreZero {
    #[inline]
    fn from(_: DwellZero) -> Self {
        Self::Dwell
    }
}

/// Elementary local contrast across a hinge (`+eps` / `-eps`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalContrast {
    Pos,
    Neg,
}

impl LocalContrast {
    /// Exact mirror involution exchanging `+eps <-> -eps` (`iota^2 = id`).
    #[inline]
    pub const fn mirror(self) -> Self {
        match self {
            Self::Pos => Self::Neg,
            Self::Neg => Self::Pos,
        }
    }

    /// Signed unit projection strictly for read-only arithmetic ledgers.
    #[inline]
    pub const fn sign_i8(self) -> i8 {
        match self {
            Self::Pos => 1,
            Self::Neg => -1,
        }
    }
}

/// Retained octal anchor (`a |-`). Distinct from `Q4Vertex` and `ScopeId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OctalAnchor(u64);

impl OctalAnchor {
    pub const ROOT: Self = Self(0);

    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Declared boundary scope identity (`B_0`). Distinct from `OctalAnchor` and `Q4Vertex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeId(u32);

impl ScopeId {
    pub const ROOT: Self = Self(0);

    #[inline]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    #[inline]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Boundary role along the SELF / BETWEEN / NOT-SELF trichotomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoundaryRole {
    NullRole,
    SelfRole,
    BetweenH1,
    NotSelf,
}

/// Closed window `[u, v]` strictly for contact support.
///
/// Compile-time distinct from `HalfOpenWindow` `(u, v]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClosedWindow {
    start: i64,
    end: i64,
}

impl ClosedWindow {
    /// Reject reversed endpoints and widths unrepresentable by `width()`.
    #[inline]
    pub const fn new(start: i64, end: i64) -> Option<Self> {
        if start <= end && end.abs_diff(start) < i64::MAX as u64 {
            Some(Self { start, end })
        } else {
            None
        }
    }

    #[inline]
    pub const fn start(self) -> i64 {
        self.start
    }

    #[inline]
    pub const fn end(self) -> i64 {
        self.end
    }

    #[inline]
    pub const fn contains(self, cut: i64) -> bool {
        cut >= self.start && cut <= self.end
    }

    #[inline]
    pub const fn width(self) -> i64 {
        self.end - self.start + 1
    }
}

/// Half-open window `(u, v]` strictly for certified return beat counts (`delta-bip`).
///
/// Compile-time distinct from `ClosedWindow` `[u, v]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HalfOpenWindow {
    start: i64,
    end: i64,
}

impl HalfOpenWindow {
    /// Reject empty, reversed or unrepresentably wide windows.
    #[inline]
    pub const fn new(start: i64, end: i64) -> Option<Self> {
        if start < end && end.abs_diff(start) <= i64::MAX as u64 {
            Some(Self { start, end })
        } else {
            None
        }
    }

    #[inline]
    pub const fn start(self) -> i64 {
        self.start
    }

    #[inline]
    pub const fn end(self) -> i64 {
        self.end
    }

    #[inline]
    pub const fn contains(self, cut: i64) -> bool {
        cut > self.start && cut <= self.end
    }

    #[inline]
    pub const fn width(self) -> i64 {
        self.end - self.start
    }
}

/// Require an explicit `HingeZero` witness; rejects `Null` and `DwellZero` at compile time.
#[inline]
pub const fn require_hinge(_: HingeZero) -> FibreZero {
    FibreZero::Hinge
}

/// Require an explicit `DwellZero` witness; rejects `Null` and `HingeZero` at compile time.
#[inline]
pub const fn require_dwell(_: DwellZero) -> FibreZero {
    FibreZero::Dwell
}

/// Require an explicit `Null` marker; rejects `HingeZero` and `DwellZero` at compile time.
#[inline]
pub const fn require_null(_: Null) -> Null {
    Null
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_width_rejects_overflow_at_construction() {
        assert_eq!(ClosedWindow::new(i64::MIN, i64::MAX), None);
        assert_eq!(HalfOpenWindow::new(i64::MIN, i64::MAX), None);
        assert_eq!(ClosedWindow::new(0, i64::MAX), None);
        assert_eq!(ClosedWindow::new(i64::MIN, -2).unwrap().width(), i64::MAX);
        assert_eq!(HalfOpenWindow::new(i64::MIN, -1).unwrap().width(), i64::MAX);
        assert_eq!(ClosedWindow::new(i64::MAX, i64::MAX).unwrap().width(), 1);
    }
}
