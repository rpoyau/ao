//! Optional host realization for a compatible direct E2 outlet. A reservation
//! borrows one native branch exclusively. It is never cloned, accepted as
//! input syntax, or passed into the blind owner. No temporal lag is assumed.
use super::{Action, Delivery, Effect, Fabric, Refusal};
use crate::motion::Return;
use crate::SheddicPath;

#[derive(Debug, PartialEq, Eq)]
pub enum Hold {
    Unbound,
    Outside,
    NoSurplus,
}

/// A single-use capability over a specific port and live owner. Dropping it
/// leaves both owners untouched. Consumption advances the sender past its tip.
pub struct Permit<'a> {
    fabric: &'a mut Fabric,
    port: usize,
    pressure: u64,
    path: SheddicPath,
}
impl Fabric {
    pub fn reserve_e2(
        &mut self,
        port: usize,
        parent: Return,
        window: (i64, i64),
        cost: u64,
    ) -> Result<Permit<'_>, Hold> {
        let p = self.ports.get(port).ok_or(Hold::Unbound)?;
        let s = self.states[p.from];
        let target = self.states[p.to];
        if !p.open
            || p.axis.is_none()
            || s.anchor == target.anchor
            || !s.binding.is_bound()
            || !target.binding.is_bound()
            || s.tip != Some(parent)
            || parent.cut != s.cut
        {
            return Err(Hold::Unbound);
        }
        let (u, v) = window;
        let width = v.checked_sub(u).filter(|&x| x > 0).ok_or(Hold::Outside)?;
        if parent.first <= u || parent.cut >= v {
            return Err(Hold::Outside);
        }
        // This profile assigns ternary standing burden to the live
        // hinge-framed return. It is distinct from temporal SADAR burden.
        let pressure = 3 * (3 + u64::from(s.completed_dwell)).min(width as u64);
        if pressure <= cost {
            return Err(Hold::NoSurplus);
        }
        let path = SheddicPath {
            x_exo: i128::from(pressure - cost),
            ..SheddicPath::ZERO
        };
        Ok(Permit {
            fabric: self,
            port,
            pressure,
            path,
        })
    }
}
impl Permit<'_> {
    pub fn deliver(self) -> Result<(Delivery, u64, SheddicPath), Refusal> {
        let Effect::Delivered(d) = self.fabric.commit(Action::Forward(self.port))? else {
            unreachable!("a successful port transfer produces a delivery")
        };
        Ok((d, self.pressure, self.path))
    }
}
