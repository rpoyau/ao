//! Manual II, single-centre coupled preparation (calculus.dec 1202–1448).
//! This optional construction consumes the mounted terms. It cannot commit
//! AFC cuts, mint Q4 return certificates or enqueue a between-owner packet.
use crate::basis::{durations, measure, Measure};
use afc_core::SelfOwner;

/// Bound the complete orientation tree, never the compressed structural form.
/// With <=16 slots and <=16 rounds, RD <=137 per slot and |response| <=137,
/// all cut, signed burden and divergence operations fit comfortably in i64.
/// A path denominator is at most 139^16 < 2^128.
pub const MAX_BITS: usize = 16;
#[derive(Debug)]
pub struct Ring {
    pub structure: Measure,
    rd: Vec<i64>,
    rounds: usize,
    start: i64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub round: usize,
    pub sender: usize,
    pub receiver: usize,
    pub sign: i64,
    pub emitted: i64,
    pub other_commit: i64,
    pub end: i64,
    pub duration: i64,
    pub lag: i64,
    pub response: i64,
    pub previous_response: i64,
    pub previous_rcd: i64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    pub word: String,
    pub mass: (u128, u128),
    pub start: i64,
    pub outer: i64,
    pub j: i64,
    pub c: i64,
    pub contacts: usize,
    pub returns: usize,
    pub div: Vec<i64>,
    pub edges: Vec<Edge>,
}

fn reduce(a: u128, b: u128) -> (u128, u128) {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    (a / x, b / x)
}
impl Ring {
    /// Call only for an explicit single-centre Counts in its original
    /// enclosure. Sums at a fusion site do not constitute that preparation.
    pub fn mounted(owner: &SelfOwner, width: u64, rounds: usize) -> Result<Self, String> {
        let counts = owner.node().carrier.terms().ok_or("unbound inventory")?;
        if counts[0] == 0 || rounds == 0 || width == 0 {
            return Err("invalid coupled preparation".into());
        }
        let n = counts
            .iter()
            .try_fold(0u128, |a, n| a.checked_add(*n))
            .ok_or("slot overflow")?;
        if n > (MAX_BITS / rounds) as u128 {
            return Err("orientation budget exceeded".into());
        }
        let structure = measure(counts, width)?;
        let mut rd = Vec::with_capacity(n as usize);
        for (count, d) in counts.into_iter().zip(durations()) {
            rd.extend(std::iter::repeat_n(d as i64, count as usize));
        }
        let formation = if n > 1 {
            rd.iter().map(|d| 2 * (d + 1)).sum()
        } else {
            0
        };
        let start = 2 * structure.rd as i64 + formation;
        Ok(Self {
            structure,
            rd,
            rounds,
            start,
        })
    }
    pub fn histories(&self) -> impl Iterator<Item = History> + '_ {
        (0..self.history_count()).map(|word| self.trace(word))
    }
    pub fn history_count(&self) -> usize {
        1usize << (self.rd.len() * self.rounds)
    }
    fn trace(&self, index: usize) -> History {
        let n = self.rd.len();
        let mut state = History {
            word: String::with_capacity(n * self.rounds),
            mass: (1, 1),
            start: self.start,
            outer: 0,
            j: 0,
            c: 0,
            contacts: if n > 1 { 2 * n } else { 0 },
            returns: 0,
            div: vec![0; n],
            edges: Vec::with_capacity(n * self.rounds),
        };
        let mut rcd = self.rd.clone();
        rcd.rotate_right(1);
        if n == 1 {
            rcd[0] = 0;
        }
        let mut response = vec![0i64; n];
        let mut cursor = self.start;
        let mut commits = vec![0; n];
        let mut signs = vec![0; n];
        for round in 0..self.rounds {
            // All slots see the same frozen predecessor state.
            for i in 0..n {
                let bit = n * self.rounds - 1 - (round * n + i);
                let sign = if (index >> bit) & 1 == 0 { 1 } else { -1 };
                signs[i] = sign;
                state.word.push(if sign > 0 { '+' } else { '-' });
                let r = response[i];
                let (num, den) = state.mass;
                state.mass = reduce(
                    num * (1 + (sign * r).max(0)) as u128,
                    den * (2 + r.abs()) as u128,
                );
                commits[i] = cursor + self.rd[i] * (self.rd[i] + rcd[i] + r.max(0));
            }
            state.returns += n;
            cursor = commits.iter().copied().max().unwrap() + 1;
            if n == 1 {
                continue;
            }
            let mut next = vec![0; n];
            // One incoming incidence per slot. These writes commute, the
            // reference pending sort is immaterial to the resulting state.
            // max(0,lag) vanishes by induction in this specific profile.
            for i in 0..n {
                let j = (i + 1) % n;
                let lag = i64::from(commits[j] <= commits[i]) - 1;
                let duration = self.rd[i];
                let end = commits[i] + 1 + duration;
                next[j] = signs[i] * duration * lag;
                state.edges.push(Edge {
                    round: round + 1,
                    sender: i,
                    receiver: j,
                    sign: signs[i],
                    emitted: commits[i],
                    other_commit: commits[j],
                    end,
                    duration,
                    lag,
                    response: next[j],
                    previous_response: response[i],
                    previous_rcd: rcd[i],
                });
                state.div[j] += next[j];
                state.div[i] -= next[j];
                state.j += next[j];
                state.c += next[j].abs();
                state.contacts += 1;
                cursor = cursor.max(end + 1);
            }
            // rcd[j] stays rd[predecessor(j)] since reflection is zero.
            response = next;
        }
        state.outer = cursor + 1 + self.structure.rd as i64;
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use afc_core::{OctalAnchor, RelationBinding, ScopeId};
    fn mounted(terms: Option<[u128; 3]>) -> SelfOwner {
        SelfOwner::new_with_terms(
            ScopeId::new(1),
            OctalAnchor::new(0),
            RelationBinding {
                arena: 1,
                site: 1,
                root: 1,
                parents: 0,
            },
            terms,
        )
    }
    #[test]
    fn bounded_before_expansion() {
        for terms in [
            None,
            Some([0, 0, 0]),
            Some([1, 0, u128::MAX]),
            Some([17, 0, 0]),
        ] {
            assert!(Ring::mounted(&mounted(terms), 6, 1).is_err());
        }
        let o = mounted(Some([1, 0, 1]));
        assert!(Ring::mounted(&o, 6, 0).is_err());
        assert!(Ring::mounted(&o, 6, usize::MAX).is_err());
        assert_eq!(
            Ring::mounted(&o, 6, 8).unwrap().history_count(),
            1 << MAX_BITS
        );
    }
    #[test]
    fn previous_response_only_enters_the_next_round() {
        let o = mounted(Some([1, 0, 1]));
        let r = Ring::mounted(&o, 6, 2).unwrap();
        let a = r.trace(0);
        let b = r.trace(4);
        assert_eq!(a.edges[0], b.edges[0]);
        assert_eq!(a.edges[1].emitted, b.edges[1].emitted);
        assert_eq!(a.edges[1].response, -b.edges[1].response);
        assert_ne!(a.edges[2].emitted, b.edges[2].emitted);
        assert_eq!(o.node().cut, 0);
        assert_eq!(o.received_packets(), 0);
    }
}
