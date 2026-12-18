//! Intrinsic transitions in the native owner runtime. No spatial chart,
//! probability, detector bin or observer callback enters these types.
//!
//! An owner keeps one live state. The public pair identifies the two sides
//! of one actual commit. A transport receipt can advance the causal label by
//! more than one. It never fills the gap with inferred events.
use crate::mapped::Input;
use afc_core::{
    BlindNode, BoundaryAdmissibility, IncomingEdge, LocalContrast, OctalAnchor, Q4Axis, Q4Vertex,
    RelationBinding, ScopeId, SelfOwner,
};

/// A specific declared realization. Each ordered incidence has its own
/// scalar coefficient in the free basis (+left, -right). Zero phase offsets,
/// neutral reflection, count comparator, duration clip and unit response gain.
/// No Lag, current sample, trajectory, comparator or detector scalar is input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountChannel {
    pub ports: [usize; 2],
    pub width: u32,
    pub weight: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Return {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub retained_start: Q4Vertex,
    pub first: i64,
    pub hinge: i64,
    pub cut: i64,
    pub reclosures: u64,
    pub outward: LocalContrast,
    pub flipped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leg {
    pub source_terms: Option<[u128; 3]>,
    pub source_binding: afc_core::RelationBinding,
    pub port: usize,
    pub from: ScopeId,
    pub to: ScopeId,
    pub axis: Q4Axis,
    pub emitted: i64,
    pub received: i64,
    pub child: Option<Return>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    pub legs: [Leg; 2],
    pub outer: Return,
    pub pressure: u64,
    pub lag: Option<i128>,
    pub lag_change: Option<i128>,
    /// Coefficient in the ordered incidence basis given by legs. Opposite
    /// signs may cancel on projection. The two provenance keys stay distinct.
    pub attention: Option<i128>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Local(Input),
    Fold { port: usize, to: ScopeId },
    Receipt(Leg),
    Turnstile(Leg, Input),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Start {
    cut: i64,
    origin: Q4Vertex,
    outward: LocalContrast,
    hinge: Option<i64>,
    leg: Option<Leg>,
}

/// The finite coordinates of this realization. IDs refer to this mounted
/// run. A conditional branch additionally carries its prefix ordinal.
/// The working carrier itself remains on SelfOwner, independent of rollover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub cut: i64,
    pub vertex: Q4Vertex,
    pub incoming: IncomingEdge,
    pub binding: RelationBinding,
    pub active_dwell: u32,
    pub completed_dwell: u32,
    /// Count structural local certificates at any start. Only compatible
    /// returns can advance the retained tip or be offered on a fold.
    pub local_returns: u64,
    pub tip: Option<Return>,
    pub contact: Option<Contact>,
    pub channel: Option<CountChannel>,
    /// The initialized current coefficient belongs only to a declared pair.
    pub current: Option<i128>,
    start: Option<Start>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    Unbound,
    Applied {
        source_cut: i64,
        increment: i128,
    },
    /// Causal delivery skipped the exact successor label. Do not backdate
    /// this response or reschedule it at some later owner cut.
    MissingSuccessor {
        source_cut: i64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motion {
    pub before: State,
    pub after: State,
    pub cause: Cause,
    pub mask: BoundaryAdmissibility,
    pub response: Response,
}

impl State {
    pub(crate) fn initial(owner: &SelfOwner) -> Self {
        let n = owner.node();
        Self {
            scope: n.scope,
            anchor: n.anchor,
            cut: n.cut,
            vertex: n.vertex,
            incoming: n.incoming,
            binding: n.carrier.binding(),
            active_dwell: n.active_dwell_burst,
            completed_dwell: n.last_dwell_m,
            local_returns: 0,
            tip: None,
            contact: None,
            channel: None,
            current: None,
            start: None,
        }
    }
    pub(crate) fn local(
        self,
        owner: &SelfOwner,
        input: Input,
        mask: BoundaryAdmissibility,
    ) -> Motion {
        self.advance(owner.node(), Cause::Local(input), mask)
    }
    pub(crate) fn advance(
        self,
        n: &BlindNode,
        cause: Cause,
        mask: BoundaryAdmissibility,
    ) -> Motion {
        debug_assert_eq!((self.scope, self.anchor), (n.scope, n.anchor));
        debug_assert!(self.cut < n.cut);
        debug_assert!(matches!(cause, Cause::Receipt(_)) || self.cut + 1 == n.cut);
        let mut next = Self {
            cut: n.cut,
            vertex: n.vertex,
            incoming: n.incoming,
            binding: n.carrier.binding(),
            active_dwell: n.active_dwell_burst,
            completed_dwell: n.last_dwell_m,
            ..self
        };
        // Only a previously committed contact can supply this cut.
        // The integer division is exact for this one-channel response.
        let mut response = Response::Unbound;
        if let Some(c) = self.contact.filter(|c| c.outer.cut == self.cut) {
            if let (Some(a), Some(j)) = (c.attention, self.current) {
                if self.cut + 1 == n.cut {
                    let increment = a / i128::from(c.pressure);
                    // |lag| <= i64::MAX, number of applications <= i64::MAX.
                    next.current = Some(j + increment);
                    response = Response::Applied {
                        source_cut: self.cut,
                        increment,
                    };
                } else {
                    // The missing response can no longer support a cumulative current.
                    next.current = None;
                    response = Response::MissingSuccessor {
                        source_cut: self.cut,
                    };
                }
            }
        }
        match cause {
            Cause::Fold { .. } => next.start = None,
            Cause::Receipt(leg) => {
                // Preserve a pending first leg only across the matching second
                // receipt. Clear it for unrelated, repeated or unbound packets.
                let keep = matches!((self.channel,self.start.and_then(|s|s.leg)),
                    (Some(rule),Some(old)) if rule.ports==[old.port,leg.port]
                    && old.child.is_some() && leg.child.is_some() && old.from!=leg.from);
                if !keep {
                    next.start = None
                }
            }
            Cause::Local(input) => {
                if self.channel.is_none() {
                    next.consume(input, None, self.vertex)
                } else {
                    next.start = None
                }
            }
            Cause::Turnstile(leg, input) => {
                if self.channel.is_some() {
                    next.consume(input, Some(leg), self.vertex)
                } else {
                    next.start = None
                }
            }
        }
        Motion {
            before: self,
            after: next,
            cause,
            mask,
            response,
        }
    }

    // Minimal, disjoint, hinge-framed closure contract used by the native
    // tracker. No return is inferred from a fold, a bare vertex or a label.
    fn consume(&mut self, input: Input, leg: Option<Leg>, previous: Q4Vertex) {
        let sign = match input {
            Input::Dwell => {
                // A pre-hinge dwell cannot be reinterpreted after step_hinge
                // resets the active burst counter.
                self.start = self.start.filter(|s| s.hinge.is_some());
                return;
            }
            Input::Hinge => {
                self.start = self.start.filter(|s| s.hinge.is_none()).map(|s| Start {
                    hinge: Some(self.cut),
                    ..s
                });
                return;
            }
            Input::Edge(_, s) => s,
        };
        if let Some(s) = self.start.take() {
            if let Some(hinge) = s.hinge {
                let pair = match (self.channel, s.leg, leg) {
                    (Some(rule), Some(x), Some(y))
                        if [x.port, y.port] == rule.ports
                            && x.axis == y.axis
                            && x.from != y.from
                            && x.child.is_some()
                            && y.child.is_some()
                            && s.cut < y.received
                            && y.received < hinge =>
                    {
                        Some([x, y])
                    }
                    _ => None,
                };
                if (self.channel.is_none() || pair.is_some())
                    && s.origin == self.vertex
                    && sign == s.outward.mirror()
                {
                    self.local_returns += 1;
                    // No rebasing map is declared by this narrow profile.
                    // Keep the first retained start of this owner lineage.
                    if self.tip.is_some_and(|p| p.retained_start != s.origin) {
                        return;
                    }
                    let id = Return {
                        retained_start: s.origin,
                        scope: self.scope,
                        anchor: self.anchor,
                        first: s.cut,
                        hinge,
                        cut: self.cut,
                        reclosures: self.tip.map_or(0, |r| r.reclosures + 1),
                        outward: s.outward,
                        flipped: self.tip.is_some_and(|r| r.outward != s.outward),
                    };
                    self.tip = Some(id);
                    if let (Some(rule), Some(legs)) = (self.channel, pair) {
                        self.bind(id, rule, legs)
                    }
                    return;
                }
            }
        }
        let admitted = match (self.channel, leg) {
            (None, None) => true,
            (Some(rule), Some(l)) => rule.ports[0] == l.port && l.child.is_some(),
            _ => false,
        };
        if admitted {
            self.start = Some(Start {
                cut: self.cut,
                origin: previous,
                outward: sign,
                hinge: None,
                leg,
            })
        }
    }

    fn bind(&mut self, outer: Return, rule: CountChannel, legs: [Leg; 2]) {
        let [Some(a), Some(b)] = legs.map(|l| l.child) else {
            unreachable!()
        };
        let prev = self.contact;
        let lag = (prev.is_some() && a.reclosures != 0 && b.reclosures != 0)
            .then_some(i128::from(a.reclosures) - i128::from(b.reclosures));
        let lag_change = lag.zip(prev.and_then(|c| c.lag)).map(|(x, y)| x - y);
        // RD may exceed u32 even though both the weight and width fit.
        // The clipped pressure fits u64, and |lag| <= i64::MAX local cuts.
        let rd = 3 + u64::from(self.completed_dwell);
        let pressure = u64::from(rule.weight) * rd.min(u64::from(rule.width));
        let attention = lag.map(|l| l * i128::from(pressure));
        self.contact = Some(Contact {
            legs,
            outer,
            pressure,
            lag,
            lag_change,
            attention,
        });
    }
}
