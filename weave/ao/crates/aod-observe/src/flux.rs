//! R03a bound reads. The transport layer supplies construction identities.
//! An incidence alone does not supply pressure, lag, a contact, or shedding.
use crate::construction::{Book, Proof};
use afc_core::{HalfOpenWindow, OctalAnchor, ScopeId};
use std::num::NonZeroU32;

/// A binary construction links two distinct inner occurrences in delivery
/// order. It exposes the exact witnesses by reference, without unfolding them.
#[derive(Debug, Clone, Copy)]
pub struct Incidence<'a> {
    pub outer: &'a Proof,
    pub ordered: [&'a Proof; 2],
    pub window: HalfOpenWindow,
}

impl Book {
    pub fn incidence(&self, id: usize, window: HalfOpenWindow) -> Option<Incidence<'_>> {
        let outer = self.proofs.get(id)?;
        let [i, j] = outer.inputs?;
        if !window.contains(outer.cut) || i.child >= id || j.child >= id || i.child == j.child {
            return None;
        }
        Some(Incidence {
            outer,
            ordered: [self.proofs.get(i.child)?, self.proofs.get(j.child)?],
            window,
        })
    }
}

/// Conditional projection with the operand widths from the detached R03a
/// reference reader. A is the supplied lag times oriented incidence. N is a
/// fixed basis width. The caller is responsible for the physical compression.
#[derive(Clone, Copy, Debug)]
pub struct Sadar<'a, const N: usize> {
    pub binding: Incidence<'a>,
    pub contact: u64,
    pub pressure: u32,
    pub attention: [i32; N],
    pub denominator: NonZeroU32,
}

#[derive(Debug)]
pub struct Flux<'a, const N: usize> {
    pub channel: Sadar<'a, N>,
    pub numerators: [i64; N],
}
impl<'a, const N: usize> Sadar<'a, N> {
    pub fn read(self) -> Flux<'a, N> {
        // u32 * i32 fits i64 over the entire input domain.
        Flux {
            numerators: self
                .attention
                .map(|a| i64::from(self.pressure) * i64::from(a)),
            channel: self,
        }
    }
}

/// Pre-bound components at a single address and transition in one basis.
/// Each term is mandatory, including a declared zero. Entered membership
/// in moving_stokes does not establish a shedding contribution.
#[derive(Clone, Debug)]
pub struct Movement<const N: usize> {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub cut: i64,
    pub window: HalfOpenWindow,
    pub before: u16,
    pub after: u16,
    pub cross: [i128; N],
    pub sweep: [i128; N],
    pub shedding: [i128; N],
}
#[derive(Debug)]
pub struct MovingFlux<'a, const N: usize> {
    pub transition: &'a Movement<N>,
    pub outward: [i128; N],
}
#[derive(Debug, PartialEq, Eq)]
pub enum ReadFailure {
    OutsideWindow,
    Overflow,
}
impl<const N: usize> Movement<N> {
    pub fn read(&self) -> Result<MovingFlux<'_, N>, ReadFailure> {
        if !self.window.contains(self.cut) {
            return Err(ReadFailure::OutsideWindow);
        }
        let mut outward = [0; N];
        for (i, value) in outward.iter_mut().enumerate() {
            let (x, s, h) = (self.cross[i], self.sweep[i], self.shedding[i]);
            // If the final answer fits, at least one pairing fits too.
            *value = x
                .checked_sub(s)
                .and_then(|n| n.checked_add(h))
                .or_else(|| x.checked_add(h).and_then(|n| n.checked_sub(s)))
                .or_else(|| h.checked_sub(s).and_then(|n| n.checked_add(x)))
                .ok_or(ReadFailure::Overflow)?;
        }
        Ok(MovingFlux {
            transition: self,
            outward,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supplied_movement_uses_both_memberships_and_all_signed_components() {
        // Manual RC-032 supplied totals plus a cancellation at the width limit.
        let mut capture = Movement {
            scope: ScopeId::ROOT,
            anchor: OctalAnchor::ROOT,
            cut: 1,
            window: HalfOpenWindow::new(0, 1).unwrap(),
            before: 0b1111,
            after: 0b11110,
            cross: [8, i128::MAX],
            sweep: [3, -1],
            shedding: [2, -1],
        };
        let result = capture.read().unwrap();
        assert_eq!(result.outward, [7, i128::MAX]);
        assert!(std::ptr::eq(result.transition, &capture));
        capture.shedding[1] = 0;
        assert_eq!(capture.read().unwrap_err(), ReadFailure::Overflow);
        capture.cut = 0;
        assert_eq!(capture.read().unwrap_err(), ReadFailure::OutsideWindow);
    }
}

/// A declared count-comparison read. No phase argument is accepted.
/// The i->j basis remains attached, even for a zero coefficient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountChannel {
    pub proof: usize,
    pub children: [usize; 2],
    pub incidence: [usize; 2],
    pub reclosures: [u64; 2],
    pub pressure: u64,
    pub surplus: u64,
    pub lag: Option<i128>,
    pub change: Option<i128>,
    pub oriented_count_flux: Option<i128>,
}
impl Book {
    /// Origin-to-current prefixes on a bound pair. Zero oriented offsets.
    /// The pressure window clips local branch duration, not the cadence prefix.
    pub fn channel(&self, id: usize, width: u32, weight: u32, cost: u64) -> Option<CountChannel> {
        if width == 0 || weight == 0 {
            return None;
        }
        let p = self.proofs.get(id)?;
        let [a, b] = p.inputs?;
        if a.child >= id || b.child >= id || a.child == b.child {
            return None;
        }
        let left = &self.proofs[a.child];
        let right = &self.proofs[b.child];
        let incidence = [left.occurrence, right.occurrence];
        if incidence[0] == incidence[1] {
            return None;
        }
        let counts = [left.reclosures, right.reclosures];
        // A count difference is an eligible lag only on a repeated ordered
        // contact. Two already recurrent children can also meet for the first
        // time. Their individual reclosures cannot qualify that first contact.
        let prior_counts = |index: usize| {
            let r = self.proofs.get(index)?;
            let prior_id = r.prior.filter(|&n| n < index)?;
            let prior = self.proofs.get(prior_id)?;
            if prior.occurrence != r.occurrence || prior.cut >= r.cut {
                return None;
            }
            let [i, j] = prior.inputs?;
            if i.child >= prior_id || j.child >= prior_id {
                return None;
            }
            let x = self.proofs.get(i.child)?;
            let y = self.proofs.get(j.child)?;
            if [x.occurrence, y.occurrence] != incidence {
                return None;
            }
            Some((prior_id, [x.reclosures, y.reclosures]))
        };
        let previous = prior_counts(id);
        let diff = |[a, b]: [u64; 2]| i128::from(a) - i128::from(b);
        let lag = previous
            .filter(|_| !counts.contains(&0))
            .map(|_| diff(counts));
        let change = previous
            .filter(|(i, v)| !v.contains(&0) && prior_counts(*i).is_some())
            .and_then(|(_, v)| lag.map(|x| x - diff(v)));
        let rd = 3 + u64::from(p.events[2].dwell_burst_len);
        let pressure = u64::from(weight) * rd.min(u64::from(width));
        Some(CountChannel {
            proof: id,
            children: [a.child, b.child],
            incidence,
            reclosures: counts,
            pressure,
            surplus: pressure.saturating_sub(cost),
            lag,
            change,
            oriented_count_flux: match lag {
                Some(l) => Some(l.checked_mul(i128::from(pressure))?),
                None => None,
            },
        })
    }
}

/// One route per retained proof. Admission is a separate declared port read.
/// No endpoint, action or owner is mutated by route validation.
#[derive(Debug, Clone, Copy)]
pub struct RouteRead {
    pub path: ao_runtime::SheddicPath,
    pub pressure: i128,
    pub linked: bool,
}
impl Book {
    /// Proof order is topological. Propagate two child reads once per link.
    /// A fresh cursor reads one local window per proof in this fixture.
    pub fn chain_routes(
        &self,
        cfg: ao_runtime::RebalanceConfig,
        admitted: &[bool],
    ) -> Option<Vec<RouteRead>> {
        let mut out: Vec<RouteRead> = Vec::new();
        out.try_reserve_exact(self.proofs.len()).ok()?;
        let mut spent = vec![false; self.proofs.len()];
        for (id, p) in self.proofs.iter().enumerate() {
            let duration = 3 + i128::from(p.events[2].dwell_burst_len);
            let row = ao_runtime::SheddicCursor::new(cfg)
                .ok()?
                .advance(duration, 0)
                .ok()?;
            let mut linked = true;
            if let Some(legs) = p.inputs {
                for l in legs {
                    if l.child >= id || spent[l.child] {
                        return None;
                    }
                    let sub = out[l.child];
                    let prior = &self.proofs[l.child];
                    if l.fold.cut <= prior.cut
                        || l.receipt.cut <= l.fold.cut
                        || l.receipt.cut >= p.cut
                    {
                        return None;
                    }
                    let allowed = *admitted.get(l.port)?;
                    linked &=
                        sub.linked && (prior.inputs.is_none() || (sub.path.x_exo > 0 && allowed));
                    spent[l.child] = true;
                }
            }
            out.push(RouteRead {
                path: row.shed_path,
                pressure: row.pressure_p,
                linked,
            });
        }
        Some(out)
    }
}
