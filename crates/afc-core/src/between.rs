//! Multi-owner per-`SELF` isolation and move-only `BETWEEN` SPSC channel (`#![no_std]`).
//!
//! Enforces:
//! - Distinct per-`SELF` owners (`ScopeId` + `OctalAnchor` + isolated `BlindNode` + isolated `CommitTrace`).
//! - Explicit cross-owner direct write rejection (`OwnerIsolationError::CrossOwnerWriteDenied`).
//! - Move-only linear `BetweenPacket` (non-`Copy`, non-`Clone`) crossing `BETWEEN` strictly when `adm == 1`.

use crate::carrier::CarrierAtom;
use crate::fabric::{
    BlindNode, BoundaryAdmissibility, CommitEvent, CommitKind, CommitTrace, FoldedEnvelope,
    PostHingeChoice, StepOutcome,
};
use crate::q4::Q4Axis;
use crate::types::{DwellZero, HingeZero, LocalContrast, OctalAnchor, ScopeId};

/// Error returned when a foreign `SELF` attempts direct mutation of another owner's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerIsolationError {
    CrossOwnerWriteDenied {
        caller: ScopeId,
        target: ScopeId,
    },
}

/// Error returned by a move-only `BETWEEN` channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BetweenError {
    BoundaryClosed,
    UnauthorizedSender { caller: ScopeId, expected: ScopeId },
    UnauthorizedReceiver { caller: ScopeId, expected: ScopeId },
    ChannelFull,
    ChannelEmpty,
    InvalidEnvelopeIntegrity,
    ReceiverCapacityExhausted,
}

/// Move-only linear packet crossing `BETWEEN` (intentionally non-`Copy`, non-`Clone`).
#[derive(Debug, PartialEq, Eq)]
pub struct BetweenPacket {
    pub from_scope: ScopeId,
    pub to_scope: ScopeId,
    pub emit_cut: i64,
    pub envelope: FoldedEnvelope,
}

/// Isolated per-`SELF` owner holding its own `BlindNode` and private `CommitTrace`.
///
/// External scopes cannot directly mutate this owner; all cross-owner interaction
/// MUST traverse a move-only `BetweenChannel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelfOwner {
    scope: ScopeId,
    anchor: OctalAnchor,
    node: BlindNode,
    trace: CommitTrace,
    received_packets: u32,
}

impl SelfOwner {
    #[inline]
    pub const fn new(scope: ScopeId, anchor: OctalAnchor) -> Self {
        Self {
            scope,
            anchor,
            node: BlindNode::blank(scope, anchor),
            trace: CommitTrace::new(),
            received_packets: 0,
        }
    }

    #[inline]
    pub const fn scope(&self) -> ScopeId {
        self.scope
    }

    #[inline]
    pub const fn anchor(&self) -> OctalAnchor {
        self.anchor
    }

    #[inline]
    pub const fn node(&self) -> &BlindNode {
        &self.node
    }

    #[inline]
    pub const fn trace(&self) -> &CommitTrace {
        &self.trace
    }

    #[inline]
    pub const fn received_packets(&self) -> u32 {
        self.received_packets
    }

    #[inline]
    pub fn set_start_cut(&mut self, caller: ScopeId, cut: i64) -> Result<(), OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        self.node.cut = cut;
        Ok(())
    }

    #[inline]
    pub fn step_edge(
        &mut self,
        caller: ScopeId,
        adm: &BoundaryAdmissibility,
        axis: Q4Axis,
        contrast: LocalContrast,
    ) -> Result<StepOutcome, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        Ok(self.node.step_edge(adm, axis, contrast, &mut self.trace))
    }

    #[inline]
    pub fn step_hinge(
        &mut self,
        caller: ScopeId,
        adm: &BoundaryAdmissibility,
        witness: HingeZero,
    ) -> Result<StepOutcome, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        Ok(self.node.step_hinge(adm, witness, &mut self.trace))
    }

    #[inline]
    pub fn step_dwell(
        &mut self,
        caller: ScopeId,
        adm: &BoundaryAdmissibility,
        witness: DwellZero,
    ) -> Result<StepOutcome, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        Ok(self.node.step_dwell(adm, witness, &mut self.trace))
    }

    #[inline]
    pub fn step_post_hinge_choice(
        &mut self,
        caller: ScopeId,
        adm: &BoundaryAdmissibility,
        choice: PostHingeChoice,
        axis: Q4Axis,
    ) -> Result<StepOutcome, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        Ok(self
            .node
            .step_post_hinge_choice(adm, choice, axis, &mut self.trace))
    }

    /// Fold current state into a linear move-only `BetweenPacket` bound to `to_scope`.
    pub fn fold_for_between(
        &mut self,
        caller: ScopeId,
        to_scope: ScopeId,
    ) -> Result<Option<BetweenPacket>, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        let Some(envelope) = self.node.fold_up(&mut self.trace) else {
            return Ok(None);
        };
        Ok(Some(BetweenPacket {
            from_scope: self.scope,
            to_scope,
            emit_cut: self.node.cut,
            envelope,
        }))
    }

    /// Internal reception commit strictly authorized by `BetweenChannel`.
    fn commit_between_reception(&mut self, packet: &BetweenPacket) -> Result<(), BetweenError> {
        if !packet.envelope.verify_integrity() {
            return Err(BetweenError::InvalidEnvelopeIntegrity);
        }
        // Causal cross-owner handoff advances receiver cut strictly past emit_cut (`k_recv > k_emit`)
        let next_cut = if self.node.cut >= packet.emit_cut {
            self.node.cut + 1
        } else {
            packet.emit_cut + 1
        };
        self.node.cut = next_cut;
        self.received_packets += 1;

        let ok = self.trace.push(CommitEvent {
            cut: self.node.cut,
            scope: self.scope,
            anchor: self.anchor,
            kind: CommitKind::BetweenRecv,
            prev_vertex: packet.envelope.origin_vertex,
            vertex: packet.envelope.end_vertex,
            incoming: packet.envelope.incoming,
            atom: CarrierAtom::HINGE,
            dwell_burst_len: packet.envelope.dwell_m,
            cert_digest: packet.envelope.cert_digest,
        });
        if !ok {
            return Err(BetweenError::ReceiverCapacityExhausted);
        }
        Ok(())
    }

    pub fn expose_envelope(
        &mut self,
        caller: ScopeId,
        envelope: &FoldedEnvelope,
    ) -> Result<Option<crate::carrier::OrderedCarrier>, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        Ok(self.node.expose_down(envelope, &mut self.trace))
    }

    /// Per-cycle O(1) working carrier/trace rollover after DPS ring & `.t3b` commit.
    pub fn rollover_cycle_in_place(
        &mut self,
        caller: ScopeId,
    ) -> Result<(), OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        self.node.rollover_working_buffers(&mut self.trace);
        Ok(())
    }

    /// Advance this outer-octave owner strictly via an arriving folded `TurnstileEvent`.
    pub fn step_octave_turnstile(
        &mut self,
        caller: ScopeId,
        adm: &BoundaryAdmissibility,
        event: Option<&crate::fabric::TurnstileEvent>,
    ) -> Result<StepOutcome, OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller,
                target: self.scope,
            });
        }
        Ok(self.node.step_octave_turnstile(adm, event, &mut self.trace))
    }

    #[inline]
    pub fn trace_digest(&self) -> u64 {
        self.trace.structural_digest()
    }
}

/// Move-only SPSC bidirectional `BETWEEN` channel connecting two distinct `SELF` owners.
///
/// Admissibility `adm in {0, 1}` controls whether packets may cross (`B_iso` vs `B_ring`).
#[derive(Debug)]
pub struct BetweenChannel {
    owner_a: ScopeId,
    owner_b: ScopeId,
    adm: u8,
    a_to_b: Option<BetweenPacket>,
    b_to_a: Option<BetweenPacket>,
    delivered_a_to_b: u32,
    delivered_b_to_a: u32,
    blocked_attempts: u32,
}

impl BetweenChannel {
    pub const fn new(owner_a: ScopeId, owner_b: ScopeId, adm: u8) -> Self {
        Self {
            owner_a,
            owner_b,
            adm: adm & 1,
            a_to_b: None,
            b_to_a: None,
            delivered_a_to_b: 0,
            delivered_b_to_a: 0,
            blocked_attempts: 0,
        }
    }

    #[inline]
    pub const fn adm(&self) -> u8 {
        self.adm
    }

    #[inline]
    pub fn set_adm(&mut self, adm: u8) {
        self.adm = adm & 1;
    }

    #[inline]
    pub const fn delivered_total(&self) -> u32 {
        self.delivered_a_to_b + self.delivered_b_to_a
    }

    #[inline]
    pub const fn blocked_attempts(&self) -> u32 {
        self.blocked_attempts
    }

    /// Move `packet` from `owner_a` into the `BETWEEN` boundary slot (requires `adm == 1`).
    pub fn send_a_to_b(
        &mut self,
        sender: &SelfOwner,
        packet: BetweenPacket,
    ) -> Result<(), BetweenError> {
        if sender.scope() != self.owner_a || packet.from_scope != self.owner_a {
            return Err(BetweenError::UnauthorizedSender {
                caller: sender.scope(),
                expected: self.owner_a,
            });
        }
        if self.adm == 0 {
            self.blocked_attempts += 1;
            return Err(BetweenError::BoundaryClosed);
        }
        if self.a_to_b.is_some() {
            return Err(BetweenError::ChannelFull);
        }
        self.a_to_b = Some(packet);
        Ok(())
    }

    /// Deliver the move-only packet from `BETWEEN` into `owner_b` (exactly-once).
    pub fn recv_at_b(&mut self, receiver: &mut SelfOwner) -> Result<BetweenPacket, BetweenError> {
        if receiver.scope() != self.owner_b {
            return Err(BetweenError::UnauthorizedReceiver {
                caller: receiver.scope(),
                expected: self.owner_b,
            });
        }
        let packet = self.a_to_b.take().ok_or(BetweenError::ChannelEmpty)?;
        receiver.commit_between_reception(&packet)?;
        self.delivered_a_to_b += 1;
        Ok(packet)
    }

    /// Move `packet` from `owner_b` into the `BETWEEN` boundary slot (requires `adm == 1`).
    pub fn send_b_to_a(
        &mut self,
        sender: &SelfOwner,
        packet: BetweenPacket,
    ) -> Result<(), BetweenError> {
        if sender.scope() != self.owner_b || packet.from_scope != self.owner_b {
            return Err(BetweenError::UnauthorizedSender {
                caller: sender.scope(),
                expected: self.owner_b,
            });
        }
        if self.adm == 0 {
            self.blocked_attempts += 1;
            return Err(BetweenError::BoundaryClosed);
        }
        if self.b_to_a.is_some() {
            return Err(BetweenError::ChannelFull);
        }
        self.b_to_a = Some(packet);
        Ok(())
    }

    /// Deliver the move-only packet from `BETWEEN` into `owner_a` (exactly-once).
    pub fn recv_at_a(&mut self, receiver: &mut SelfOwner) -> Result<BetweenPacket, BetweenError> {
        if receiver.scope() != self.owner_a {
            return Err(BetweenError::UnauthorizedReceiver {
                caller: receiver.scope(),
                expected: self.owner_a,
            });
        }
        let packet = self.b_to_a.take().ok_or(BetweenError::ChannelEmpty)?;
        receiver.commit_between_reception(&packet)?;
        self.delivered_b_to_a += 1;
        Ok(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_owner_isolation_and_move_only_between() {
        let sa = ScopeId::new(10);
        let sb = ScopeId::new(20);
        let mut a = SelfOwner::new(sa, OctalAnchor::new(1));
        let mut b = SelfOwner::new(sb, OctalAnchor::new(2));
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;

        // Cross-owner direct write must be rejected with zero mutation to target owner
        let b_digest_before = b.trace_digest();
        let err = b.step_edge(sa, &adm, Q4Axis::E1, LocalContrast::Pos);
        assert_eq!(
            err,
            Err(OwnerIsolationError::CrossOwnerWriteDenied {
                caller: sa,
                target: sb
            })
        );
        assert_eq!(b.trace_digest(), b_digest_before);

        // Authorized local steps succeed independently
        assert_eq!(
            a.step_edge(sa, &adm, Q4Axis::E1, LocalContrast::Pos),
            Ok(StepOutcome::Committed)
        );
        assert_eq!(
            a.step_hinge(sa, &adm, HingeZero),
            Ok(StepOutcome::Committed)
        );
        assert_eq!(
            a.step_edge(sa, &adm, Q4Axis::E1, LocalContrast::Neg),
            Ok(StepOutcome::Committed)
        );
        // Non-interference: owner B untouched while owner A steps
        assert_eq!(b.trace_digest(), b_digest_before);

        // Closed BETWEEN (adm = 0) blocks packet crossing
        let mut ch_iso = BetweenChannel::new(sa, sb, 0);
        let pkt_iso = a.fold_for_between(sa, sb).unwrap().unwrap();
        assert_eq!(ch_iso.send_a_to_b(&a, pkt_iso), Err(BetweenError::BoundaryClosed));
        assert_eq!(ch_iso.delivered_total(), 0);

        // Open BETWEEN (adm = 1) transfers move-only packet exactly once
        let mut ch_open = BetweenChannel::new(sa, sb, 1);
        let pkt = a.fold_for_between(sa, sb).unwrap().unwrap();
        let expected_carrier = pkt.envelope.inner_carrier;
        assert!(ch_open.send_a_to_b(&a, pkt).is_ok());
        let delivered = ch_open.recv_at_b(&mut b).unwrap();
        assert_eq!(delivered.envelope.inner_carrier, expected_carrier);
        // Second receive sees empty slot (exactly-once delivery)
        assert_eq!(ch_open.recv_at_b(&mut b), Err(BetweenError::ChannelEmpty));
        assert_eq!(b.received_packets(), 1);
    }
}
