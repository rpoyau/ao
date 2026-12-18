//! Optional Q4 chart for the finite support accounting in Main, Appendices B
//! and H. Here q abstract directions occupy E1 through Eq. Only the availability
//! of an axis is lowered into the local H1 mask. Multiplicity remains attached
//! to its incidence. A shell grants no contact, return, duration or transfer.
//!
//! The ordered Fractal and inventory remain authoritative. This projection
//! deliberately forgets order and cannot identify a lineage on its own.

use crate::inventory::{self, Entry};
use crate::topology::{Fractal, Node};

const BASIS: [(u64, u64); 3] = [(3, 3), (3, 4), (1, 2)];
const OVERFLOW: &str = "Q4 shell support overflow";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shell {
    /// Number of leaf ports carried on each of E1, E2, E3, E4.
    pub incidence: [u128; 4],
    /// Sum of n * q^p over structural terms, independent of the live walks.
    pub walks: u128,
    /// Sum of n * q over structural terms, also the sum of incidence.
    pub shell: u128,
}

impl Shell {
    pub fn mask(&self) -> [u8; 4] {
        self.incidence.map(|n| u8::from(n != 0))
    }

    fn primitive(p: u64, q: u64) -> Result<Self, String> {
        if p == 0 || !(1..=4).contains(&q) {
            return Err("Q4 shell requires positive p and one to four directions".into());
        }
        // Exponents of any size fit for q = 1. With q >= 2, any exponent
        // outside u32 already exceeds the representable u128 result.
        let walks = if q == 1 {
            1
        } else {
            u128::from(q)
                .checked_pow(u32::try_from(p).map_err(|_| OVERFLOW)?)
                .ok_or(OVERFLOW)?
        };
        let mut incidence = [0; 4];
        incidence[..q as usize].fill(1);
        Ok(Self {
            incidence,
            walks,
            shell: u128::from(q),
        })
    }

    fn add(&mut self, term: Self, n: u128) -> Result<(), String> {
        let accumulate = |old: u128, value: u128| {
            value
                .checked_mul(n)
                .and_then(|v| old.checked_add(v))
                .ok_or(OVERFLOW)
        };
        self.walks = accumulate(self.walks, term.walks)?;
        self.shell = accumulate(self.shell, term.shell)?;
        for (x, y) in self.incidence.iter_mut().zip(term.incidence) {
            *x = accumulate(*x, y)?;
        }
        Ok(())
    }
}

/// Project a validated inventory into a chart indexed by the same node IDs.
/// Validate the supplied table before trusting any of its operand indices.
/// Repeats multiply summaries and chain interiors use the stored unique path.
pub fn lower(t: &Fractal, table: &[Entry]) -> Result<Vec<Shell>, String> {
    if inventory::lower(t)? != table {
        return Err("Q4 shell inventory mismatch".into());
    }
    let mut out = Vec::with_capacity(table.len());
    for (node, entry) in t.nodes.iter().zip(table) {
        let mut s = Shell::default();
        match *node {
            Node::Input => return Err("Q4 shell needs a bound support".into()),
            Node::Support { p, q, .. } => s = Shell::primitive(p, q)?,
            Node::Counts { .. } => {
                let counts = entry.counts.ok_or("missing Q4 basis counts")?;
                for ((p, q), n) in BASIS.into_iter().zip(counts) {
                    s.add(Shell::primitive(p, q)?, n)?;
                }
            }
            _ => {
                let scale = match *node {
                    Node::Repeat { count, .. } => u128::from(count),
                    _ => 1,
                };
                for &input in &entry.inputs {
                    s.add(out[input], scale)?;
                }
            }
        }
        // Also keep the combined support Pi representable.
        s.walks.checked_add(s.shell).ok_or(OVERFLOW)?;
        out.push(s);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::compile_fractal;

    fn shells(src: &str) -> Result<Vec<Shell>, String> {
        let t = compile_fractal(src).unwrap();
        lower(&t, &inventory::lower(&t)?)
    }

    #[test]
    fn two_centres_retain_individual_contributions_and_reverse() {
        let pair = |a, b| {
            shells(&format!(
                "0|- a = 1;{a};1:6\n0|- b = 1;{b};1:6\n1|- c = a ++ b"
            ))
            .unwrap()
        };
        let (hh, hd, dh) = (pair(0, 0), pair(0, 1), pair(1, 0));
        let h = Shell {
            incidence: [2, 2, 1, 0],
            walks: 29,
            shell: 5,
        };
        let d = Shell {
            incidence: [3, 3, 2, 1],
            walks: 93,
            shell: 9,
        };
        assert_eq!(
            hd,
            [
                h,
                d,
                h,
                d,
                Shell {
                    incidence: [5, 5, 3, 1],
                    walks: 122,
                    shell: 14
                }
            ]
        );
        assert_eq!(dh, [d, h, d, h, hd[4]]);
        assert_eq!(
            hh,
            [
                h,
                h,
                h,
                h,
                Shell {
                    incidence: [4, 4, 2, 0],
                    walks: 58,
                    shell: 10
                }
            ]
        );
        assert_eq!(hh[4].mask(), [1, 1, 1, 0]);
        assert_eq!(hd[4].mask(), [1, 1, 1, 1]);
    }

    #[test]
    fn symbolic_repeats_and_multiple_folds_preserve_chain_middle_once() {
        let n = u64::MAX;
        let v=shells(&format!("0|- a = 3:3:6\n0|- b = 3:4:6\n0|- c = 1:2:6\n0|- path = a -- b -- c\n1|- layer = path:8\n2|- upper = layer^{n}:ring")).unwrap();
        let n = u128::from(n);
        assert_eq!(v.len(), 9);
        assert_eq!(v[3], v[5]);
        assert_eq!(
            v[8],
            Shell {
                incidence: [3 * n, 3 * n, 2 * n, n],
                walks: 93 * n,
                shell: 9 * n
            }
        );
    }

    #[test]
    fn nonbasis_leaf_and_empty_inventory() {
        let v = shells(&format!(
            "0|- x = {}:1:6\n0|- y = 2:2:8\n0|- z = x ++ y\n0|- empty = 0;0;0:6",
            u64::MAX
        ))
        .unwrap();
        assert_eq!(
            v[2],
            Shell {
                incidence: [2, 1, 0, 0],
                walks: 5,
                shell: 3
            }
        );
        assert_eq!(v[3].mask(), [0; 4]);
    }

    #[test]
    fn reject_unknown_inputs_wrong_chart_and_stale_table() {
        assert!(shells("0|- a = 3:5:6")
            .unwrap_err()
            .contains("four directions"));
        let mut t = compile_fractal("0|- a = 3:3:6").unwrap();
        let mut table = inventory::lower(&t).unwrap();
        table[0].inputs.push(usize::MAX);
        assert!(lower(&t, &table).is_err());
        t.nodes[0] = Node::Input;
        assert!(lower(&t, &inventory::lower(&t).unwrap()).is_err());
    }

    #[test]
    fn reject_power_product_and_sum_overflow() {
        for src in [
            "0|- a = 64:4:6",
            "0|- a = 127:2:6^2",
            "0|- a = 127:2:6\n0|- b = 127:2:6\n0|- c = a ++ b",
        ] {
            assert_eq!(shells(src).unwrap_err(), OVERFLOW);
        }
    }
}
