//! Multi-owner per-`SELF` isolation and move-only `BETWEEN` SPSC channel (`#![no_std]`).
//!
//! Enforces:
//! - Distinct per-`SELF` owners (`ScopeId` + `OctalAnchor` + isolated `BlindNode` + isolated `CommitTrace`).
//! - Explicit cross-owner direct write rejection (`OwnerIsolationError::CrossOwnerWriteDenied`).
//! - Move-only linear `BetweenPacket` (non-`Copy`, non-`Clone`) crossing `BETWEEN` strictly when `adm == 1`.

use crate::carrier::{CarrierAtom, RelationBinding};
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
    /// No receipt committed. The same packet remains in its channel slot.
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
    /// Install an opaque relation on the carrier before its first contrast.
    /// The all-zero binding is exactly equivalent to `SelfOwner::new`.
    #[inline]
    pub const fn new_bound(scope: ScopeId, anchor: OctalAnchor, binding: RelationBinding) -> Self {
        Self::new_with_terms(scope, anchor, binding, None)
    }

    /// Bind opaque source words once, before the first cut. The carrier
    /// preserves these words across working buffer clears and octave folds.
    #[inline]
    pub const fn new_with_terms(
        scope: ScopeId,
        anchor: OctalAnchor,
        binding: RelationBinding,
        terms: Option<[u128; 3]>,
    ) -> Self {
        Self {
            scope,
            anchor,
            node: BlindNode::blank_bound(scope, anchor, binding, terms),
            trace: CommitTrace::new(),
            received_packets: 0,
        }
    }

    #[inline]
    pub const fn new(scope: ScopeId, anchor: OctalAnchor) -> Self {
        Self::new_bound(scope, anchor, RelationBinding::UNBOUND)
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

    /// Check immutable source handles at the send boundary. Receipt checks
    /// the envelope digest and destination before committing anything.
    fn matches_source(&self, envelope: &FoldedEnvelope) -> bool {
        let bound = self.node.carrier.binding();
        bound.same_source(envelope.inner_carrier.binding())
            && self.node.carrier.terms() == envelope.inner_carrier.terms()
            && (!self.node.carrier.is_scoped()
                || (self.scope == envelope.scope && self.anchor == envelope.anchor))
    }

    /// Internal reception commit strictly authorized by `BetweenChannel`.
    fn commit_between_reception(&mut self, packet: &BetweenPacket) -> Result<(), BetweenError> {
        let bound = self.node.carrier.binding().is_bound();
        if !packet.envelope.verify_integrity()
            || bound != packet.envelope.inner_carrier.binding().is_bound()
            || (packet.envelope.inner_carrier.is_scoped()
                && (packet.to_scope != self.scope
                    || packet.from_scope != packet.envelope.scope
                    || packet.emit_cut != packet.envelope.fold_cut))
        {
            return Err(BetweenError::InvalidEnvelopeIntegrity);
        }
        // Reserve the causal cut and counters before committing the receipt.
        let next_cut = self
            .node
            .cut
            .max(packet.emit_cut)
            .checked_add(1)
            .ok_or(BetweenError::ReceiverCapacityExhausted)?;
        let count = self
            .received_packets
            .checked_add(1)
            .ok_or(BetweenError::ReceiverCapacityExhausted)?;
        let ok = self.trace.push(CommitEvent {
            cut: next_cut,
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
        self.node.cut = next_cut;
        self.received_packets = count;
        if bound {
            self.node
                .carrier
                .commit_parent(next_cut, packet.envelope.cert_digest);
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

    /// Same admission and mutation as step_octave_turnstile. The optional
    /// intermediate node exists exactly when a hinge actually committed.
    pub fn turnstile_cuts(
        &mut self,
        caller: ScopeId,
        adm: &BoundaryAdmissibility,
        event: Option<&crate::fabric::TurnstileEvent>,
    ) -> Result<(StepOutcome, Option<BlindNode>), OwnerIsolationError> {
        if caller != self.scope {
            return Err(OwnerIsolationError::CrossOwnerWriteDenied { caller, target: self.scope });
        }
        let mut hinge = None;
        let outcome = self.node.turnstile_cuts(adm, event, &mut self.trace, &mut hinge);
        Ok((outcome, hinge))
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

    // A full receiver can roll over and retry the same pending packet.
    // Drop corrupt packets on rejection so they cannot poison a slot forever.
    fn deliver(
        slot: &mut Option<BetweenPacket>,
        receiver: &mut SelfOwner,
        count: &mut u32,
        opposite_count: u32,
    ) -> Result<BetweenPacket, BetweenError> {
        let packet = slot.as_ref().ok_or(BetweenError::ChannelEmpty)?;
        if *count >= u32::MAX - opposite_count {
            return Err(BetweenError::ReceiverCapacityExhausted);
        }
        if let Err(error) = receiver.commit_between_reception(packet) {
            if error == BetweenError::InvalidEnvelopeIntegrity {
                *slot = None;
            }
            return Err(error);
        }
        *count += 1;
        Ok(slot.take().unwrap())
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
            self.blocked_attempts = self.blocked_attempts.saturating_add(1);
            return Err(BetweenError::BoundaryClosed);
        }
        if self.a_to_b.is_some() {
            return Err(BetweenError::ChannelFull);
        }
        if !sender.matches_source(&packet.envelope) {
            return Err(BetweenError::InvalidEnvelopeIntegrity);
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
        Self::deliver(
            &mut self.a_to_b,
            receiver,
            &mut self.delivered_a_to_b,
            self.delivered_b_to_a,
        )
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
            self.blocked_attempts = self.blocked_attempts.saturating_add(1);
            return Err(BetweenError::BoundaryClosed);
        }
        if self.b_to_a.is_some() {
            return Err(BetweenError::ChannelFull);
        }
        if !sender.matches_source(&packet.envelope) {
            return Err(BetweenError::InvalidEnvelopeIntegrity);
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
        Self::deliver(
            &mut self.b_to_a,
            receiver,
            &mut self.delivered_b_to_a,
            self.delivered_a_to_b,
        )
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


    #[test]
    fn full_receiver_preserves_pending_packet_until_successful_retry() {
        let (sa, sb) = (ScopeId::new(1), ScopeId::new(2));
        let mut a = SelfOwner::new(sa, OctalAnchor::new(1));
        let mut b = SelfOwner::new(sb, OctalAnchor::new(2));
        let mut ch = BetweenChannel::new(sa, sb, 1);
        let packet = a.fold_for_between(sa, sb).unwrap().unwrap();
        let expected = packet.envelope;
        ch.send_a_to_b(&a, packet).unwrap();
        for _ in 0..crate::fabric::MAX_TRACE_EVENTS {
            b.fold_for_between(sb, sa).unwrap().unwrap();
        }
        let before = b;
        assert_eq!(
            ch.recv_at_b(&mut b),
            Err(BetweenError::ReceiverCapacityExhausted)
        );
        assert_eq!(b, before);
        assert_eq!(ch.delivered_total(), 0);
        b.rollover_cycle_in_place(sb).unwrap();
        assert_eq!(ch.recv_at_b(&mut b).unwrap().envelope, expected);
        assert_eq!(b.node.cut, before.node.cut + 1);
        assert_eq!(
            (b.trace.len(), b.received_packets(), ch.delivered_total()),
            (1, 1, 1)
        );
        assert_eq!(ch.recv_at_b(&mut b), Err(BetweenError::ChannelEmpty));
    }

    #[test]
    fn reverse_channel_checks_cut_and_counters_before_consumption() {
        let (sa, sb) = (ScopeId::new(1), ScopeId::new(2));
        let mut a = SelfOwner::new(sa, OctalAnchor::new(1));
        let mut b = SelfOwner::new(sb, OctalAnchor::new(2));
        let mut ch = BetweenChannel::new(sa, sb, 1);
        let packet = b.fold_for_between(sb, sa).unwrap().unwrap();
        let expected = packet.envelope;
        ch.send_b_to_a(&b, packet).unwrap();
        for (cut, received, sent) in [(i64::MAX, 0, 0), (0, u32::MAX, 0), (0, 0, u32::MAX)] {
            a.node.cut = cut;
            a.received_packets = received;
            ch.delivered_a_to_b = sent;
            let before = a;
            assert_eq!(
                ch.recv_at_a(&mut a),
                Err(BetweenError::ReceiverCapacityExhausted)
            );
            assert_eq!(a, before);
            assert_eq!(ch.delivered_total(), sent);
        }
        ch.delivered_a_to_b = u32::MAX - 1;
        assert_eq!(ch.recv_at_a(&mut a).unwrap().envelope, expected);
        assert_eq!(a.node.cut, expected.fold_cut + 1);
        assert_eq!(ch.delivered_total(), u32::MAX);
        assert_eq!(ch.recv_at_a(&mut a), Err(BetweenError::ChannelEmpty));
    }
}
