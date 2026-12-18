use afc_core::{
    BetweenChannel, BetweenError, BetweenPacket, BoundaryAdmissibility, DwellZero, FoldedEnvelope,
    HingeZero, LocalContrast, OctalAnchor, Q4Axis, RelationBinding, ScopeId, SelfOwner,
    StepOutcome, TurnstileEvent, MAX_CARRIER_LEN, MAX_TRACE_EVENTS,
};
use Q4Axis::{E1, E2, E3};

const A: ScopeId = ScopeId::new(1);
const B: ScopeId = ScopeId::new(2);
const C: ScopeId = ScopeId::new(3);
const OPEN: BoundaryAdmissibility = BoundaryAdmissibility::UNIFORM_OPEN;
const AB: RelationBinding = RelationBinding {
    arena: 42,
    site: 7,
    root: 31,
    parents: 0,
};
const BB: RelationBinding = RelationBinding { site: 8, ..AB };

fn owner(scope: ScopeId, binding: RelationBinding) -> SelfOwner {
    SelfOwner::new_bound(scope, OctalAnchor::ROOT, binding)
}

fn edges(binding: RelationBinding, axes: &[Q4Axis]) -> SelfOwner {
    let mut source = owner(A, binding);
    for &axis in axes {
        assert_eq!(
            source.step_edge(A, &OPEN, axis, LocalContrast::Pos),
            Ok(StepOutcome::Committed)
        );
    }
    source
}

fn packet(source: &mut SelfOwner, target: ScopeId) -> BetweenPacket {
    source
        .fold_for_between(source.scope(), target)
        .unwrap()
        .unwrap()
}

fn receive(source: &mut SelfOwner, target: &mut SelfOwner) -> FoldedEnvelope {
    let mut channel = BetweenChannel::new(source.scope(), target.scope(), 1);
    let p = packet(source, target.scope());
    channel.send_a_to_b(source, p).unwrap();
    channel.recv_at_b(target).unwrap().envelope
}

#[test]
fn all_zero_binding_retains_original_wire_digest() {
    let zero = RelationBinding::default();
    assert_eq!(zero, RelationBinding::UNBOUND);
    assert_eq!(owner(A, zero), SelfOwner::new(A, OctalAnchor::ROOT));
    let first = packet(&mut edges(zero, &[E1, E2, E3]), B);
    let second = packet(&mut edges(zero, &[E2, E1, E3]), B);
    // Pin the original projection, including its known axis-order alias.
    assert_eq!(first.envelope.cert_digest, 0x2329_cc91_1671_609c);
    assert_eq!(first, second);
}

#[test]
fn initial_contrast_binds_all_handles_and_rejects_substitution() {
    let original = edges(AB, &[E1]);
    assert_eq!(original.node().carrier.binding(), AB);
    for other in [
        RelationBinding { arena: 12, ..AB },
        RelationBinding { root: 19, ..AB },
        RelationBinding { parents: 123, ..AB },
        BB,
        RelationBinding::UNBOUND,
    ] {
        let mut source = original;
        let mut forged = packet(&mut source, B);
        assert!(forged.envelope.verify_integrity());
        forged.envelope.inner_carrier = edges(other, &[E1]).node().carrier;
        assert!(!forged.envelope.verify_integrity());
        let mut ch = BetweenChannel::new(A, B, 1);
        let mut dest = owner(B, BB);
        if other.parents != AB.parents {
            ch.send_a_to_b(&source, forged).unwrap();
            assert_eq!(
                ch.recv_at_b(&mut dest),
                Err(BetweenError::InvalidEnvelopeIntegrity)
            );
        } else {
            assert_eq!(
                ch.send_a_to_b(&source, forged),
                Err(BetweenError::InvalidEnvelopeIntegrity)
            );
        }
        assert_eq!(dest, owner(B, BB));
        assert_eq!(ch.delivered_total(), 0);
    }
}

#[test]
fn same_vertex_incoming_and_atoms_distinguish_order_across_rollover() {
    let mut x = edges(AB, &[E1, E2, E3]);
    let mut y = edges(AB, &[E2, E1, E3]);
    for _ in 0..2 {
        let a = packet(&mut x, B).envelope;
        let b = packet(&mut y, B).envelope;
        assert_eq!(a.end_vertex, b.end_vertex);
        assert_eq!(a.incoming, b.incoming);
        assert_eq!(a.inner_carrier.as_slice(), b.inner_carrier.as_slice());
        assert_eq!(a.inner_carrier.binding(), b.inner_carrier.binding());
        assert_ne!(a.inner_carrier, b.inner_carrier);
        assert_ne!(a.cert_digest, b.cert_digest);
        assert!(!FoldedEnvelope {
            inner_carrier: b.inner_carrier,
            ..a
        }
        .verify_integrity());
        for o in [&mut x, &mut y] {
            o.rollover_cycle_in_place(A).unwrap();
            assert!(o.node().carrier.is_empty());
            assert_eq!(o.node().carrier.binding(), AB);
        }
    }
}

#[test]
fn dwell_burst_order_and_derived_carriers_preserve_provenance() {
    let make = |bursts: [usize; 2]| {
        let mut o = edges(AB, &[E1]);
        for count in bursts {
            o.step_hinge(A, &OPEN, HingeZero).unwrap();
            for _ in 0..count {
                o.step_dwell(A, &OPEN, DwellZero).unwrap();
            }
        }
        o.step_hinge(A, &OPEN, HingeZero).unwrap();
        packet(&mut o, B).envelope
    };
    let a = make([2, 1]);
    let b = make([1, 2]);
    assert_eq!(a.fold_cut, b.fold_cut);
    assert_eq!(a.dwell_m, b.dwell_m);
    assert_eq!(a.inner_carrier.as_slice(), b.inner_carrier.as_slice());
    assert_ne!(a.cert_digest, b.cert_digest);
    let c = a.inner_carrier;
    let (left, right) = c.split_at_first_hinge().unwrap();
    for derived in [
        left,
        right,
        c.mirror(),
        c.reduce_adjacent_repeats(),
        c.reduce_dwell_runs(),
    ] {
        assert_eq!(derived.binding(), AB);
    }
    let mut o = owner(A, AB);
    assert_eq!(o.expose_envelope(A, &a), Ok(Some(c)));
    assert_eq!(o.node().carrier, c);
}

#[test]
fn receipt_order_survives_nested_fold_and_rollover_without_adding_edges() {
    let nest = |axes: [Q4Axis; 2]| {
        let mut receiver = owner(B, BB);
        for axis in axes {
            let mut source = edges(AB, &[axis]);
            let prev = receiver.node().carrier.binding();
            receive(&mut source, &mut receiver);
            let next = receiver.node().carrier.binding();
            assert_ne!(prev.parents, next.parents);
            assert_eq!(
                next,
                RelationBinding {
                    parents: next.parents,
                    ..BB
                }
            );
            assert!(receiver.node().carrier.is_empty());
            receiver.rollover_cycle_in_place(B).unwrap();
            assert_eq!(receiver.node().carrier.binding(), next);
        }
        let mut outer = owner(C, RelationBinding { site: 9, ..AB });
        let middle = receive(&mut receiver, &mut outer);
        assert_eq!(middle.inner_carrier, receiver.node().carrier);
        let top = packet(&mut outer, A).envelope;
        (middle, top)
    };
    let x = nest([E1, E2]);
    let y = nest([E2, E1]);
    assert_eq!(x, nest([E1, E2]));
    for (a, b) in [(x.0, y.0), (x.1, y.1)] {
        assert_eq!(a.fold_cut, b.fold_cut);
        assert_ne!(
            a.inner_carrier.binding().parents,
            b.inner_carrier.binding().parents
        );
        assert_ne!(a.cert_digest, b.cert_digest);
    }
}

#[test]
fn failed_receipts_leave_no_lineage_and_capacity_retry_commits_once() {
    let mut source = edges(AB, &[E1]);
    for mut p in [packet(&mut source, C), packet(&mut source, B)] {
        if p.to_scope == B {
            p.emit_cut += 1;
        }
        let mut ch = BetweenChannel::new(A, B, 1);
        let mut receiver = owner(B, BB);
        ch.send_a_to_b(&source, p).unwrap();
        assert_eq!(
            ch.recv_at_b(&mut receiver),
            Err(BetweenError::InvalidEnvelopeIntegrity)
        );
        assert_eq!(receiver, owner(B, BB));
    }
    let mut receiver = owner(B, BB);
    for _ in 0..MAX_TRACE_EVENTS {
        let _ = packet(&mut receiver, C);
    }
    let before = receiver;
    let mut ch = BetweenChannel::new(A, B, 1);
    let p = packet(&mut source, B);
    ch.send_a_to_b(&source, p).unwrap();
    assert_eq!(
        ch.recv_at_b(&mut receiver),
        Err(BetweenError::ReceiverCapacityExhausted)
    );
    assert_eq!(receiver, before);
    receiver.rollover_cycle_in_place(B).unwrap();
    ch.recv_at_b(&mut receiver).unwrap();
    assert_ne!(receiver.node().carrier.binding().parents, 0);
    assert_eq!(ch.recv_at_b(&mut receiver), Err(BetweenError::ChannelEmpty));
    assert_eq!(receiver.received_packets(), 1);
}

#[test]
fn turnstile_commits_inner_provenance_without_double_counting_receipt() {
    let pass = |axis| {
        let mut receiver = owner(B, BB);
        let envelope = packet(&mut edges(AB, &[axis]), B).envelope;
        let mut event = TurnstileEvent {
            from_scope: A,
            to_scope: C,
            axis: E3,
            envelope,
        };
        assert_eq!(
            receiver.step_octave_turnstile(B, &OPEN, Some(&event)),
            Ok(StepOutcome::BlockedByBoundary)
        );
        assert_eq!(receiver.node().carrier, owner(B, BB).node().carrier);
        event.to_scope = B;
        assert_eq!(
            receiver.step_octave_turnstile(B, &OPEN, Some(&event)),
            Ok(StepOutcome::Committed)
        );
        assert_eq!(receiver.node().carrier.binding(), BB);
        packet(&mut receiver, C).envelope
    };
    let (x, y) = (pass(E1), pass(E2));
    assert_eq!(x.end_vertex, y.end_vertex);
    assert_eq!(x.inner_carrier.as_slice(), y.inner_carrier.as_slice());
    assert_ne!(x.cert_digest, y.cert_digest);
}

#[test]
fn reset_restores_seed_while_rollover_and_projections_retain_live_receipts() {
    let seed = RelationBinding { parents: 23, ..BB };
    let mut dest = owner(B, seed);
    let blank = *dest.node();
    receive(&mut edges(AB, &[E1]), &mut dest);
    let live = dest.node().carrier.binding();
    assert_ne!(live.parents, seed.parents);
    dest.rollover_cycle_in_place(B).unwrap();
    for _ in 0..2 {
        dest.step_edge(B, &OPEN, E1, LocalContrast::Pos).unwrap();
    }
    let original = *dest.node();
    let reduced = original.carrier.reduce_adjacent_repeats();
    assert_eq!(reduced.binding(), live);
    assert_eq!(reduced.len(), 1);
    assert_eq!(original.carrier.len(), 2);
    assert_eq!(*dest.node(), original);
    let mut copy = original;
    copy.reset_in_place();
    assert_eq!(copy, blank);
    assert_eq!(*dest.node(), original);
}

#[test]
fn mixed_receipts_foreign_exposure_and_stale_parent_backflow_fail_closed() {
    for (src, dst) in [
        (AB, RelationBinding::UNBOUND),
        (RelationBinding::UNBOUND, BB),
    ] {
        let mut source = owner(A, src);
        let mut receiver = owner(B, dst);
        let mut channel = BetweenChannel::new(A, B, 1);
        let p = packet(&mut source, B);
        channel.send_a_to_b(&source, p).unwrap();
        assert_eq!(
            channel.recv_at_b(&mut receiver),
            Err(BetweenError::InvalidEnvelopeIntegrity)
        );
        assert_eq!(receiver, owner(B, dst));
    }
    let mut shadow = owner(A, BB);
    let forged = packet(&mut shadow, B);
    assert!(forged.envelope.verify_integrity());
    let mut ch = BetweenChannel::new(B, A, 1);
    let mut source = edges(AB, &[E2]);
    assert_eq!(
        ch.send_b_to_a(&source, forged),
        Err(BetweenError::InvalidEnvelopeIntegrity)
    );
    let mut dest = owner(B, BB);
    let prior = packet(&mut dest, C).envelope;
    let p = packet(&mut source, B);
    ch.send_b_to_a(&source, p).unwrap();
    let foreign = ch.recv_at_a(&mut dest).unwrap().envelope;
    let after = dest;
    for env in [prior, foreign] {
        assert!(env.verify_integrity());
        assert_eq!(dest.expose_envelope(B, &env), Ok(None));
        assert_eq!(dest, after);
    }
}

#[test]
fn bound_capacity_and_cut_overflow_never_advance_history() {
    let mut source = edges(AB, &[E1; MAX_CARRIER_LEN]);
    let full = source;
    assert_eq!(
        source.step_edge(A, &OPEN, E2, LocalContrast::Pos),
        Ok(StepOutcome::CapacityExhausted)
    );
    assert_eq!(
        source.step_hinge(A, &OPEN, HingeZero),
        Ok(StepOutcome::CapacityExhausted)
    );
    assert_eq!(
        source.step_dwell(A, &OPEN, DwellZero),
        Ok(StepOutcome::CapacityExhausted)
    );
    assert_eq!(source, full);
    let mut receiver = owner(B, BB);
    receiver.set_start_cut(B, i64::MAX).unwrap();
    let max = receiver;
    let mut ch = BetweenChannel::new(A, B, 1);
    let p = packet(&mut source, B);
    ch.send_a_to_b(&source, p).unwrap();
    assert_eq!(
        ch.recv_at_b(&mut receiver),
        Err(BetweenError::ReceiverCapacityExhausted)
    );
    assert_eq!(
        receiver.step_edge(B, &OPEN, E1, LocalContrast::Pos),
        Ok(StepOutcome::CapacityExhausted)
    );
    assert_eq!(
        receiver.step_hinge(B, &OPEN, HingeZero),
        Ok(StepOutcome::CapacityExhausted)
    );
    assert_eq!(
        receiver.step_dwell(B, &OPEN, DwellZero),
        Ok(StepOutcome::CapacityExhausted)
    );
    assert_eq!(receiver.fold_for_between(B, C), Ok(None));
    assert_eq!(receiver, max);
    assert_eq!(ch.delivered_total(), 0);
}

const WORDS: [u128; 3] = [u128::MAX, 1 << 127, (1 << 93) + 29];

fn with_terms(binding: RelationBinding, terms: Option<[u128; 3]>) -> SelfOwner {
    SelfOwner::new_with_terms(A, OctalAnchor::ROOT, binding, terms)
}

#[test]
fn absent_and_explicit_zero_differ_without_changing_legacy_folds() {
    let legacy = packet(&mut owner(A, AB), B);
    assert_eq!(legacy.envelope.cert_digest, 0x4194_b384_c03c_e09e);
    for binding in [AB, RelationBinding::UNBOUND] {
        let empty = packet(&mut with_terms(binding, None), B);
        let zero = packet(&mut with_terms(binding, Some([0; 3])), B);
        assert_eq!(empty, packet(&mut owner(A, binding), B));
        assert_eq!(empty.envelope.inner_carrier.terms(), None);
        assert_eq!(zero.envelope.inner_carrier.terms(), Some([0; 3]));
        assert_ne!(empty.envelope.inner_carrier, zero.envelope.inner_carrier);
        assert_ne!(empty.envelope.cert_digest, zero.envelope.cert_digest);
    }
}

#[test]
fn each_term_bit_is_bound_by_fold_and_store_integrity() {
    use afc_core::StoreBeatEnvelope;
    let base = packet(&mut with_terms(AB, Some(WORDS)), B).envelope;
    let stored = StoreBeatEnvelope::from_folded(A, &base, 1, 2).unwrap();
    assert_eq!(stored.expose_carrier(), Some(base.inner_carrier));
    for bit in 0..384 {
        let mut words = WORDS;
        words[bit / 128] ^= 1 << (bit % 128);
        let carrier = with_terms(AB, Some(words)).node().carrier;
        assert!(!FoldedEnvelope {
            inner_carrier: carrier,
            ..base
        }
        .verify_integrity());
        assert_eq!(
            StoreBeatEnvelope { carrier, ..stored }.expose_carrier(),
            None
        );
    }
}

#[test]
fn valid_same_site_substitutions_fail_before_send_or_exposure() {
    for binding in [AB, RelationBinding::UNBOUND] {
        for (original, substitute) in [
            (Some(WORDS), Some([0; 3])),
            (Some([0; 3]), None),
            (None, Some(WORDS)),
        ] {
            let mut source = with_terms(binding, original);
            let before = source;
            let forged = packet(&mut with_terms(binding, substitute), B);
            assert!(forged.envelope.verify_integrity());
            assert_eq!(source.expose_envelope(A, &forged.envelope), Ok(None));
            assert_eq!(source, before);
            let mut ch = BetweenChannel::new(A, B, 1);
            assert_eq!(
                ch.send_a_to_b(&source, forged),
                Err(BetweenError::InvalidEnvelopeIntegrity)
            );
            assert_eq!(
                ch.recv_at_b(&mut owner(B, BB)),
                Err(BetweenError::ChannelEmpty)
            );
            let reverse = packet(&mut with_terms(binding, substitute), B);
            assert_eq!(
                BetweenChannel::new(B, A, 1).send_b_to_a(&source, reverse),
                Err(BetweenError::InvalidEnvelopeIntegrity)
            );
        }
    }
}

#[test]
fn opaque_words_survive_projection_exposure_rollover_and_reset() {
    let mut source = with_terms(AB, Some(WORDS));
    let mut legacy = owner(A, AB);
    for o in [&mut source, &mut legacy] {
        o.step_edge(A, &OPEN, E1, LocalContrast::Pos).unwrap();
        o.step_hinge(A, &OPEN, HingeZero).unwrap();
        o.step_dwell(A, &OPEN, DwellZero).unwrap();
        o.step_edge(A, &OPEN, E1, LocalContrast::Neg).unwrap();
    }
    assert_eq!(source.trace(), legacy.trace());
    let c = source.node().carrier;
    assert_eq!(c.as_slice(), legacy.node().carrier.as_slice());
    assert_eq!(c.mirror().mirror(), c);
    let (left, right) = c.split_at_first_hinge().unwrap();
    for derived in [
        left,
        right,
        c.mirror(),
        c.reduce_dwell_runs(),
        c.reduce_adjacent_repeats(),
    ] {
        assert_eq!(derived.terms(), Some(WORDS));
    }
    let e = packet(&mut source, B).envelope;
    source.rollover_cycle_in_place(A).unwrap();
    assert!(source.node().carrier.is_empty());
    assert_eq!(source.node().carrier.terms(), Some(WORDS));
    assert_eq!(source.expose_envelope(A, &e), Ok(Some(c)));
    let mut copy = *source.node();
    copy.reset_in_place();
    assert_eq!(copy, *with_terms(AB, Some(WORDS)).node());
}

#[test]
fn nested_receipts_retain_local_terms_and_commit_inner_provenance() {
    let nest = |inner| {
        let mut source = with_terms(AB, Some(inner));
        let mut middle = SelfOwner::new_with_terms(B, OctalAnchor::ROOT, BB, Some(WORDS));
        let first = receive(&mut source, &mut middle);
        assert_eq!(first.inner_carrier.terms(), Some(inner));
        let event = TurnstileEvent {
            from_scope: A,
            to_scope: B,
            axis: E2,
            envelope: first,
        };
        assert_eq!(
            middle.step_octave_turnstile(B, &OPEN, Some(&event)),
            Ok(StepOutcome::Committed)
        );
        let mut outer = owner(C, RelationBinding { site: 9, ..AB });
        let second = receive(&mut middle, &mut outer);
        assert_eq!(second.inner_carrier.terms(), Some(WORDS));
        outer.rollover_cycle_in_place(C).unwrap();
        let third = packet(&mut outer, A).envelope;
        assert_eq!(third.inner_carrier.terms(), None);
        [second, third]
    };
    for (x, y) in nest([0; 3]).into_iter().zip(nest([0, 0, 1])) {
        assert_eq!(x.fold_cut, y.fold_cut);
        assert_eq!(x.end_vertex, y.end_vertex);
        assert_eq!(x.inner_carrier.as_slice(), y.inner_carrier.as_slice());
        assert_ne!(
            x.inner_carrier.binding().parents,
            y.inner_carrier.binding().parents
        );
        assert_ne!(x.cert_digest, y.cert_digest);
    }
}

#[test]
fn unbound_words_still_require_an_authentic_source_and_emit_cut() {
    let mut a = with_terms(RelationBinding::UNBOUND, Some(WORDS));
    let mut b = SelfOwner::new(B, OctalAnchor::ROOT);
    let mut ch = BetweenChannel::new(A, B, 1);
    let substitution = SelfOwner::new_with_terms(
        A,
        OctalAnchor::new(9),
        RelationBinding::UNBOUND,
        Some(WORDS),
    );
    let p = packet(&mut a, B);
    assert_eq!(
        ch.send_a_to_b(&substitution, p),
        Err(BetweenError::InvalidEnvelopeIntegrity)
    );
    let mut altered = packet(&mut a, B);
    altered.emit_cut += 1;
    ch.send_a_to_b(&a, altered).unwrap();
    assert_eq!(
        ch.recv_at_b(&mut b),
        Err(BetweenError::InvalidEnvelopeIntegrity)
    );
    assert_eq!(b, SelfOwner::new(B, OctalAnchor::ROOT));
    let env = receive(&mut a, &mut b);
    assert_eq!(env.inner_carrier.terms(), Some(WORDS));
    let mut event = TurnstileEvent {
        from_scope: C,
        to_scope: B,
        axis: E2,
        envelope: env,
    };
    assert_eq!(
        b.step_octave_turnstile(B, &OPEN, Some(&event)),
        Ok(StepOutcome::BlockedByBoundary)
    );
    event.from_scope = A;
    assert_eq!(
        b.step_octave_turnstile(B, &OPEN, Some(&event)),
        Ok(StepOutcome::Committed)
    );
}
