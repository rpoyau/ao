//! Native R03a descriptors. References index an immutable, topologically
//! ordered table. A repeat retains a template and an ordinal interval.
//! Validation touches the stored syntax and its digits only. It never issues
//! a cut, realizes a multiplicity, or turns a proposed carry into a receipt.

use crate::relations::{Error, Kind, Relation};
use std::collections::BTreeSet;

/// Canonical unsigned decimal magnitude, including values above u128::MAX.
/// Only IDs into materialized tables use machine-sized integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nat(pub &'static str);

impl Nat {
    pub const ZERO: Self = Self("0");
    pub const ONE: Self = Self("1");

    fn valid(self) -> bool {
        !self.0.is_empty()
            && (self == Self::ZERO || !self.0.starts_with('0'))
            && self.0.bytes().all(|d| d.is_ascii_digit())
    }

    fn positive(self) -> bool {
        self.valid() && self != Self::ZERO
    }

    fn odd(self) -> bool {
        self.0.as_bytes().last().is_some_and(|d| d % 2 == 1)
    }

    /// Check target = factor * sum(terms) without converting any magnitude to
    /// a machine word. Each column adds at most 9*9 + 9 + 9 = 99.
    fn matches_sum(self, terms: impl Iterator<Item = Nat>, factor: Nat) -> bool {
        if !self.valid() || !factor.positive() {
            return false;
        }
        let mut out = vec![0u8; self.0.len()];
        for term in terms {
            if !term.valid() {
                return false;
            }
            for (i, d) in term.0.bytes().rev().enumerate() {
                if d == b'0' {
                    continue;
                }
                let mut carry = 0;
                let mut pos = i;
                for f in factor.0.bytes().rev() {
                    let Some(slot) = out.get_mut(pos) else {
                        return false;
                    };
                    let value = *slot + (d - b'0') * (f - b'0') + carry;
                    *slot = value % 10;
                    carry = value / 10;
                    pos += 1;
                }
                while carry != 0 {
                    let Some(slot) = out.get_mut(pos) else {
                        return false;
                    };
                    let value = *slot + carry;
                    *slot = value % 10;
                    carry = value / 10;
                    pos += 1;
                }
            }
        }
        out.iter().rev().map(|d| d + b'0').eq(self.0.bytes())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Ao,
    Oa,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dion {
    Alpha,
    Omega,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Pair {
        p: Nat,
        q: Nat,
        width: Option<Nat>,
        yro: bool,
    },
    Joined {
        terms: &'static [(Nat, Nat)],
        width: Nat,
    },
    Counts {
        counts: [Nat; 3],
        width: Nat,
        yro: bool,
        require_neutral: bool,
    },
    /// Exactly one structural hinge with a separate number of optional dwell roles.
    Hinge { epsilon: i8, dwell: Nat },
    /// A declared duon form is syntax. It supplies no certified return.
    Duon {
        first: Dion,
        pivot: i8,
        second: Dion,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingDressing {
    pub nominal: [Nat; 3],
    pub requested_total_c: Nat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charge {
    pub negative: bool,
    pub magnitude: Nat,
    pub pending: Option<PendingDressing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Support {
        occurrence: usize,
        hand: Option<Hand>,
        form: Support,
    },
    /// Symbolic ordinals [0, count).
    Repeat { template: usize, count: Nat },
    Shell {
        encloses: usize,
        width: Nat,
        yro: bool,
    },
    /// Candidate cyclic adjacency with unit stride modulo gates.
    Ring { gates: Nat },
    /// A required coordinate map. The destination is Relation.coord.
    Carry {
        inner_root: usize,
        from: &'static str,
    },
    /// Ordered adjacent centres with their shared-seat multiplicity.
    Link {
        seats: &'static [(usize, usize, u8)],
    },
    /// All listed occurrences share one proposed incident hinge.
    Fusion { centres: &'static [usize] },
    /// Ordered regions with unresolved links.
    Cut {
        regions: &'static [usize],
        charge: Option<Charge>,
    },
    /// Ordered interfaces without shared seats.
    Bath {
        interfaces: &'static [(usize, usize)],
    },
    /// Disjoint occurrences without interfaces.
    Union { regions: &'static [usize] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Payload {
    pub op: Op,
    pub inventory: Option<[Nat; 3]>,
    pub implicit: bool,
}

fn check(ok: bool) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Error::Topology)
    }
}

// The three inventory columns of lang/topology.py. An unknown basis leaves
// the inventory absent while preserving the complete non-reduced pair.
fn pair_inventory(pairs: &[(Nat, Nat)], declared: Option<[Nat; 3]>) -> bool {
    let mut bins = [0usize; 3];
    for &(p, q) in pairs {
        let col = match (p.0, q.0) {
            ("3", "3") => 0,
            ("3", "4") => 1,
            ("1", "2") => 2,
            _ => return declared.is_none(),
        };
        bins[col] += 1;
    }
    declared.is_some_and(|counts| counts.iter().zip(bins).all(|(n, b)| n.0 == b.to_string()))
}

impl Payload {
    fn support_valid(&self, form: Support, hand: Option<Hand>) -> bool {
        if self.implicit
            != matches!(
                form,
                Support::Counts {
                    require_neutral: true,
                    ..
                }
            )
        {
            return false;
        }
        match form {
            Support::Pair { p, q, width, yro } => {
                p.positive()
                    && q.positive()
                    && width.is_none_or(Nat::positive)
                    && (!yro || width.is_some_and(Nat::odd))
                    && pair_inventory(&[(p, q)], self.inventory)
            }
            Support::Joined { terms, width } => {
                terms.len() >= 2
                    && width.positive()
                    && !width.odd()
                    && terms.iter().all(|(p, q)| p.positive() && q.positive())
                    && pair_inventory(terms, self.inventory)
            }
            Support::Counts {
                counts,
                width,
                yro,
                require_neutral,
            } => {
                self.inventory == Some(counts)
                    && width.positive()
                    && width.odd() == yro
                    && (!require_neutral
                        || (counts[0].positive() && counts[0] == counts[2] && !yro))
            }
            Support::Hinge { epsilon, dwell } => {
                self.inventory.is_none()
                    && dwell.valid()
                    && matches!(epsilon, -1 | 1)
                    && hand.is_none_or(|h| (h == Hand::Ao) == (epsilon == 1))
            }
            Support::Duon { pivot, .. } => self.inventory.is_none() && (-1..=1).contains(&pivot),
        }
    }

    fn charge_valid(&self, charge: Charge) -> bool {
        let (a, c) = match (self.inventory, charge.pending, self.implicit) {
            (Some([a, _, c]), None, false) => (a, c),
            (None, Some(pending), true) if pending.nominal.iter().all(|v| v.valid()) => {
                (pending.nominal[0], pending.requested_total_c)
            }
            _ => return false,
        };
        let (large, small) = if charge.negative { (c, a) } else { (a, c) };
        charge.magnitude.positive()
            && large.matches_sum([small, charge.magnitude].into_iter(), Nat::ONE)
    }

    /// Verify the local form, including the incidence order and exact magnitudes.
    pub fn validate(&self, r: &Relation) -> Result<(), Error> {
        let ids = r.inputs;
        check(Nat(r.extent).positive() && self.inventory.iter().flatten().all(|n| n.valid()))?;
        if ids.len() > 1 {
            check(ids.iter().collect::<BTreeSet<_>>().len() == ids.len())?;
        }
        check(match (r.kind, self.op) {
            (Kind::Support, Op::Support { hand, form, .. }) => {
                ids.is_empty() && r.extent == "1" && self.support_valid(form, hand)
            }
            (Kind::Repeat, Op::Repeat { template, count }) => ids == [template] && count.positive(),
            (
                Kind::Shell,
                Op::Shell {
                    encloses,
                    width,
                    yro,
                },
            ) => ids == [encloses] && width.positive() && width.odd() == yro,
            (Kind::Ring, Op::Ring { gates }) => {
                ids.len() == 1 && gates.positive() && gates != Nat::ONE
            }
            (Kind::Carry, Op::Carry { inner_root, from }) => {
                ids == [inner_root] && !from.is_empty() && from != r.coord
            }
            (Kind::Link, Op::Link { seats }) => {
                ids.len() >= 2
                    && seats.len() == ids.len() - 1
                    && seats
                        .iter()
                        .zip(ids.windows(2))
                        .all(|(&(a, b, n), w)| w == [a, b] && (1..=3).contains(&n))
            }
            (Kind::Fusion, Op::Fusion { centres }) => ids.len() >= 2 && centres == ids,
            (Kind::Cut, Op::Cut { regions, charge }) => {
                ids.len() >= 2 && regions == ids && charge.is_none_or(|c| self.charge_valid(c))
            }
            (Kind::Bath, Op::Bath { interfaces }) => {
                ids.len() >= 2
                    && interfaces.len() == ids.len() - 1
                    && interfaces
                        .iter()
                        .zip(ids.windows(2))
                        .all(|(&(a, b), w)| w == [a, b])
            }
            (Kind::Union, Op::Union { regions }) => ids.len() >= 2 && regions == ids,
            _ => false,
        })
    }

    /// Check one row against already validated children. No recursive descent.
    pub fn validate_inputs(&self, i: usize, table: &[Relation]) -> Result<(), Error> {
        let r = table.get(i).ok_or(Error::Topology)?;
        check(r.inputs.iter().all(|&j| j < i))?;
        if let Op::Support { occurrence, .. } = self.op {
            return check(occurrence == i);
        }
        let children = || r.inputs.iter().map(|&j| &table[j]);
        let source = if let Op::Carry { from, .. } = self.op {
            from
        } else {
            r.coord
        };
        check(children().all(|child| child.coord == source))?;
        if let Op::Ring { gates } = self.op {
            let child = children().next().ok_or(Error::Topology)?;
            check(match child.payload.op {
                Op::Repeat { count, .. } => gates == count,
                Op::Link { .. } => gates.0 == child.inputs.len().to_string(),
                _ => false,
            })?;
        }
        let factor = if let Op::Repeat { count, .. } = self.op {
            count
        } else {
            Nat::ONE
        };
        check(self.implicit == children().any(|child| child.payload.implicit))?;
        check(Nat(r.extent).matches_sum(children().map(|child| Nat(child.extent)), factor))?;
        let expected = match self.op {
            Op::Cut {
                charge: Some(Charge {
                    pending: Some(p), ..
                }),
                ..
            } => Some(p.nominal),
            _ => self.inventory,
        };
        if children().any(|child| child.payload.inventory.is_none()) {
            return check(expected.is_none());
        }
        let totals = expected.ok_or(Error::Topology)?;
        for (k, total) in totals.into_iter().enumerate() {
            let parts = children().filter_map(|child| child.payload.inventory.map(|v| v[k]));
            check(total.matches_sum(parts, factor))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: Kind, ids: &'static [usize], op: Op) -> Relation {
        Relation {
            kind,
            coord: "chart",
            inputs: ids,
            extent: "1",
            exact: "unchanged",
            key: "unchanged",
            payload: Payload {
                op,
                inventory: None,
                implicit: false,
            },
        }
    }

    fn hinge() -> Relation {
        row(
            Kind::Support,
            &[],
            Op::Support {
                occurrence: 0,
                hand: Some(Hand::Ao),
                form: Support::Hinge {
                    epsilon: 1,
                    dwell: Nat::ZERO,
                },
            },
        )
    }

    fn check_table(rows: &[Relation]) -> Result<(), Error> {
        for (i, r) in rows.iter().enumerate() {
            r.payload.validate(r)?;
            r.payload.validate_inputs(i, rows)?;
        }
        Ok(())
    }

    #[test]
    fn reject_wrong_hinge_hand_and_bad_dwell() {
        assert_eq!(check_table(&[hinge()]), Ok(()));
        for (sign, dwell) in [(-1, "0"), (1, "-1"), (0, "1"), (1, "00"), (1, "")] {
            let mut r = hinge();
            r.payload.op = Op::Support {
                occurrence: 0,
                hand: Some(Hand::Ao),
                form: Support::Hinge {
                    epsilon: sign,
                    dwell: Nat(dwell),
                },
            };
            assert_eq!(check_table(&[r]), Err(Error::Topology));
        }
    }

    #[test]
    fn reject_alias_collapses_and_misordered_incidence() {
        for (kind, op) in [
            (
                Kind::Link,
                Op::Link {
                    seats: &[(0, 2, 1), (2, 1, 1)],
                },
            ),
            (
                Kind::Link,
                Op::Link {
                    seats: &[(0, 1, 1), (1, 2, 4)],
                },
            ),
            (
                Kind::Fusion,
                Op::Fusion {
                    centres: &[0, 1, 1],
                },
            ),
            (
                Kind::Bath,
                Op::Bath {
                    interfaces: &[(0, 1)],
                },
            ),
            (
                Kind::Union,
                Op::Union {
                    regions: &[2, 1, 0],
                },
            ),
            (
                Kind::Cut,
                Op::Cut {
                    regions: &[0, 2, 1],
                    charge: None,
                },
            ),
            (
                Kind::Fusion,
                Op::Link {
                    seats: &[(0, 1, 1), (1, 2, 1)],
                },
            ),
        ] {
            let r = row(kind, &[0, 1, 2], op);
            assert_eq!(r.payload.validate(&r), Err(Error::Topology));
        }
        let r = row(Kind::Union, &[0, 0], Op::Union { regions: &[0, 0] });
        assert_eq!(r.payload.validate(&r), Err(Error::Topology));
    }

    #[test]
    fn source_and_occurrence_must_match() {
        let mut r = row(
            Kind::Carry,
            &[0],
            Op::Carry {
                inner_root: 0,
                from: "foreign",
            },
        );
        r.coord = "outside";
        assert_eq!(check_table(&[hinge(), r]), Err(Error::Topology));
        assert_eq!(check_table(&[hinge(), hinge()]), Err(Error::Topology));
        for (child, width) in [(1, "6"), (0, "7"), (0, "06"), (0, "0")] {
            let r = row(
                Kind::Shell,
                &[0],
                Op::Shell {
                    encloses: child,
                    width: Nat(width),
                    yro: false,
                },
            );
            assert_eq!(check_table(&[hinge(), r]), Err(Error::Topology));
        }
    }

    #[test]
    fn large_repeat_keeps_ordinal_range_and_ring_modulus_exact() {
        const BIG: Nat = Nat("340282366920938463463374607431768211456");
        for (extent, gates, expected) in [
            (BIG, BIG, Ok(())),
            (Nat("2"), BIG, Err(Error::Topology)),
            (BIG, Nat("2"), Err(Error::Topology)),
        ] {
            let mut repeat = row(
                Kind::Repeat,
                &[0],
                Op::Repeat {
                    template: 0,
                    count: BIG,
                },
            );
            repeat.extent = extent.0;
            let mut ring = row(Kind::Ring, &[1], Op::Ring { gates });
            ring.extent = extent.0;
            assert_eq!(check_table(&[hinge(), repeat, ring]), expected);
        }
        assert!(BIG.matches_sum(
            [Nat("170141183460469231731687303715884105728")].into_iter(),
            Nat("2")
        ));
        assert!(Nat("999900").matches_sum([Nat("99"), Nat("1")].into_iter(), Nat("9999")));
    }

    #[test]
    fn pending_dressing_is_distinct_from_bound_inventory() {
        let nominal = [Nat("2"), Nat::ZERO, Nat("2")];
        let mut r = row(
            Kind::Cut,
            &[0, 1],
            Op::Cut {
                regions: &[0, 1],
                charge: Some(Charge {
                    negative: false,
                    magnitude: Nat::ONE,
                    pending: Some(PendingDressing {
                        nominal,
                        requested_total_c: Nat::ONE,
                    }),
                }),
            },
        );
        r.payload.implicit = true;
        assert_eq!(r.payload.validate(&r), Ok(()));
        r.payload.inventory = Some(nominal);
        assert_eq!(r.payload.validate(&r), Err(Error::Topology));
    }
}
