//! Blind, isotropic local Q4 cut fabric (`E4 + 0_H + 0_D`) driven strictly by
//! declared `BoundaryAdmissibility`, with live `xxxxx... is x` dwell collapse
//! and lossless `Fold↑` / `Expose↓` certificate envelopes.

use crate::carrier::{CarrierAtom, OrderedCarrier};
use crate::q4::{IncomingEdge, Q4Axis, Q4Vertex};
use crate::types::{BoundaryRole, DwellZero, HingeZero, LocalContrast, OctalAnchor, ScopeId};

/// Fixed `#![no_std]` trace capacity for committed local events.
pub const MAX_TRACE_EVENTS: usize = 256;

/// Result of attempting a local step under a declared `BoundaryAdmissibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepOutcome {
    Committed,
    BlockedByBoundary,
    CapacityExhausted,
}

/// Classification of a committed local Stratum-0 event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommitKind {
    EdgeStep,
    HingeEntry,
    DwellStep,
    FoldUp,
    ExposeDown,
    BetweenRecv,
}

/// Boundary admissibility and nonnegative integer weights declared at `d_T R`.
///
/// Admissibility entries are strictly `0` (closed) or `1` (admitted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoundaryAdmissibility {
    pub adm_e4: [u8; 4],
    pub adm_hinge: u8,
    pub adm_dwell: u8,
    pub adm_link: u8,
    pub weights_e4: [u32; 4],
    pub weight_neg: u32,
    pub weight_dwell: u32,
    pub weight_pos: u32,
}

impl BoundaryAdmissibility {
    /// Uniform isotropic open boundary (`adm = 1`, equal unit weights).
    pub const UNIFORM_OPEN: Self = Self {
        adm_e4: [1, 1, 1, 1],
        adm_hinge: 1,
        adm_dwell: 1,
        adm_link: 1,
        weights_e4: [1, 1, 1, 1],
        weight_neg: 1,
        weight_dwell: 1,
        weight_pos: 1,
    };

    /// Branchless masked post-hinge weights `[w(-eps), w(0_D), w(+eps)]`.
    ///
    /// Toggling `adm_dwell` from `1` to `0` projects `3 -> 2` directly by
    /// arithmetic masking with zero core branches.
    #[inline]
    pub const fn post_hinge_masked_weights(&self) -> [u32; 3] {
        let dwell_mask = (self.adm_dwell & 1) as u32;
        [
            self.weight_neg,
            self.weight_dwell * dwell_mask,
            self.weight_pos,
        ]
    }

    /// Branchless masked `E4` weights `[w(e1), w(e2), w(e3), w(e4)]`.
    #[inline]
    pub const fn e4_masked_weights(&self) -> [u32; 4] {
        [
            self.weights_e4[0] * ((self.adm_e4[0] & 1) as u32),
            self.weights_e4[1] * ((self.adm_e4[1] & 1) as u32),
            self.weights_e4[2] * ((self.adm_e4[2] & 1) as u32),
            self.weights_e4[3] * ((self.adm_e4[3] & 1) as u32),
        ]
    }

    /// Enumerate strictly the admissible post-hinge choices (`count in 0..=3`)
    /// driven by masked weights with zero hardcoded branch assumptions.
    #[inline]
    pub const fn admissible_post_hinge_choices(&self) -> ([PostHingeChoice; 3], usize) {
        let w = self.post_hinge_masked_weights();
        let mut choices = [PostHingeChoice::NegContrast; 3];
        let mut count = 0usize;
        if w[0] > 0 {
            choices[count] = PostHingeChoice::NegContrast;
            count += 1;
        }
        if w[1] > 0 {
            choices[count] = PostHingeChoice::Dwell;
            count += 1;
        }
        if w[2] > 0 {
            choices[count] = PostHingeChoice::PosContrast;
            count += 1;
        }
        (choices, count)
    }
}

/// Admissible continuation slot after entering a structural hinge `0_H`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostHingeChoice {
    NegContrast,
    Dwell,
    PosContrast,
}

/// Committed local step emitted strictly for downstream read-only inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommitEvent {
    pub cut: i64,
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub kind: CommitKind,
    pub prev_vertex: Q4Vertex,
    pub vertex: Q4Vertex,
    pub incoming: IncomingEdge,
    pub atom: CarrierAtom,
    /// Exact dwell multiplicity of the active post-hinge dwell burst (preserving
    /// `m in {0, 2}` parity evidence with `0` retained `DwellStep` trace growth).
    pub dwell_burst_len: u32,
    /// Certificate digest for `FoldUp` / `ExposeDown` / `BetweenRecv` events (`0` otherwise).
    pub cert_digest: u64,
}

/// Fixed-capacity `#![no_std]` trace of committed local events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitTrace {
    events: [CommitEvent; MAX_TRACE_EVENTS],
    len: usize,
}

impl CommitTrace {
    pub const EMPTY_EVENT: CommitEvent = CommitEvent {
        cut: 0,
        scope: ScopeId::ROOT,
        anchor: OctalAnchor::ROOT,
        kind: CommitKind::DwellStep,
        prev_vertex: Q4Vertex::ORIGIN,
        vertex: Q4Vertex::ORIGIN,
        incoming: IncomingEdge::Root,
        atom: CarrierAtom::DWELL,
        dwell_burst_len: 0,
        cert_digest: 0,
    };

    #[inline]
    pub const fn new() -> Self {
        Self {
            events: [Self::EMPTY_EVENT; MAX_TRACE_EVENTS],
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, ev: CommitEvent) -> bool {
        if self.len >= MAX_TRACE_EVENTS {
            return false;
        }
        self.events[self.len] = ev;
        self.len += 1;
        true
    }

    #[inline]
    pub fn as_slice(&self) -> &[CommitEvent] {
        &self.events[..self.len]
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// O(1) in-place trace reset (`len = 0`, zero 16 KB stack memset).
    #[inline]
    pub fn clear_in_place(&mut self) {
        self.len = 0;
    }

    /// Deterministic structural digest over all committed events in this trace.
    pub fn structural_digest(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut i = 0;
        while i < self.len {
            let e = self.events[i];
            h = mix_u64(h, e.cut as u64);
            h = mix_u64(h, e.scope.raw() as u64);
            h = mix_u64(h, e.anchor.raw());
            h = mix_u64(h, e.kind as u64);
            h = mix_u64(h, e.prev_vertex.bits() as u64);
            h = mix_u64(h, e.vertex.bits() as u64);
            h = mix_u64(h, match e.incoming {
                IncomingEdge::Root => 0,
                IncomingEdge::Axis(a) => (a.index() as u64) + 1,
            });
            h = mix_u64(h, atom_tag(e.atom) as u64);
            h = mix_u64(h, e.dwell_burst_len as u64);
            h = mix_u64(h, e.cert_digest);
            i += 1;
        }
        h
    }
}

/// Reversible folded certificate produced by `Fold↑` and verified/unpacked by `Expose↓`.
///
/// Preserves the exact inner `OrderedCarrier`, origin/end `Q4` vertices, incoming edge,
/// dwell multiplicity `m`, scope/anchor provenance, and a tamper-evident structural digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldedEnvelope {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub origin_vertex: Q4Vertex,
    pub end_vertex: Q4Vertex,
    pub incoming: IncomingEdge,
    pub fold_cut: i64,
    pub dwell_m: u32,
    pub inner_carrier: OrderedCarrier,
    pub cert_digest: u64,
}

impl FoldedEnvelope {
    pub fn compute_digest(
        scope: ScopeId,
        anchor: OctalAnchor,
        origin_vertex: Q4Vertex,
        end_vertex: Q4Vertex,
        incoming: IncomingEdge,
        fold_cut: i64,
        dwell_m: u32,
        inner_carrier: &OrderedCarrier,
    ) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        h = mix_u64(h, scope.raw() as u64);
        h = mix_u64(h, anchor.raw());
        h = mix_u64(h, origin_vertex.bits() as u64);
        h = mix_u64(h, end_vertex.bits() as u64);
        h = mix_u64(
            h,
            match incoming {
                IncomingEdge::Root => 0,
                IncomingEdge::Axis(a) => (a.index() as u64) + 1,
            },
        );
        h = mix_u64(h, fold_cut as u64);
        h = mix_u64(h, dwell_m as u64);
        h = mix_u64(h, inner_carrier.len() as u64);
        let slice = inner_carrier.as_slice();
        let mut i = 0;
        while i < slice.len() {
            h = mix_u64(h, atom_tag(slice[i]) as u64);
            i += 1;
        }
        h
    }

    #[inline]
    pub fn verify_integrity(&self) -> bool {
        let expected = Self::compute_digest(
            self.scope,
            self.anchor,
            self.origin_vertex,
            self.end_vertex,
            self.incoming,
            self.fold_cut,
            self.dwell_m,
            &self.inner_carrier,
        );
        self.cert_digest == expected && self.cert_digest != 0
    }
}

/// Native octave-turnstile arrival event carrying a verified inner-octave `FoldedEnvelope`
/// across a `BETWEEN` channel into an outer-octave `BlindNode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnstileEvent {
    pub from_scope: ScopeId,
    pub to_scope: ScopeId,
    pub envelope: FoldedEnvelope,
    pub axis: Q4Axis,
}

#[inline]
const fn mix_u64(mut h: u64, v: u64) -> u64 {
    h ^= v;
    h.wrapping_mul(0x100000001b3)
}

#[inline]
const fn atom_tag(atom: CarrierAtom) -> u8 {
    match atom {
        CarrierAtom::POS => 0x01,
        CarrierAtom::NEG => 0x02,
        CarrierAtom::HINGE => 0x03,
        CarrierAtom::DWELL => 0x04,
    }
}

/// Identical blind local `Q4` node.
///
/// Every step is governed directly by `BoundaryAdmissibility`, performs live
/// `xxxxx... is x` dwell collapse with `0` retained `CommitTrace` growth on
/// `0_D` bursts, and knows nothing about higher-stratum closures, motifs,
/// handedness, or FRG rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlindNode {
    pub scope: ScopeId,
    pub anchor: OctalAnchor,
    pub origin_vertex: Q4Vertex,
    pub vertex: Q4Vertex,
    pub incoming: IncomingEdge,
    pub role: BoundaryRole,
    pub cut: i64,
    pub carrier: OrderedCarrier,
    /// Live dwell counter for the active post-hinge dwell burst (exact `m` parity witness).
    pub active_dwell_burst: u32,
    /// Last completed post-hinge dwell burst count (retained across subsequent edge step).
    pub last_dwell_m: u32,
    /// True once the single collapsed `0_D` slot for the active burst has been written.
    dwell_slot_written: bool,
    /// Count of steps blocked by `adm == 0` boundaries (observable telemetry, zero state drift).
    pub blocked_steps: u32,
}

impl BlindNode {
    #[inline]
    pub const fn blank(scope: ScopeId, anchor: OctalAnchor) -> Self {
        Self {
            scope,
            anchor,
            origin_vertex: Q4Vertex::ORIGIN,
            vertex: Q4Vertex::ORIGIN,
            incoming: IncomingEdge::Root,
            role: BoundaryRole::SelfRole,
            cut: 0,
            carrier: OrderedCarrier::empty(),
            active_dwell_burst: 0,
            last_dwell_m: 0,
            dwell_slot_written: false,
            blocked_steps: 0,
        }
    }

    /// O(1) in-place node reset preserving `scope`/`anchor` with zero array memset.
    #[inline]
    pub fn reset_in_place(&mut self) {
        self.origin_vertex = Q4Vertex::ORIGIN;
        self.vertex = Q4Vertex::ORIGIN;
        self.incoming = IncomingEdge::Root;
        self.role = BoundaryRole::SelfRole;
        self.cut = 0;
        self.carrier.clear_in_place();
        self.active_dwell_burst = 0;
        self.last_dwell_m = 0;
        self.dwell_slot_written = false;
        self.blocked_steps = 0;
    }

    /// Per-cycle in-place carrier/trace rollover after DPS ring & `.t3b` commit.
    ///
    /// Clears the working carrier and trace buffers in O(1) while preserving monotonic
    /// `cut`, `vertex`, `origin_vertex`, `incoming`, and `last_dwell_m` so a persistent
    /// chamber runs unboundedly (`>= 512` continuous cycles) in flat memory.
    #[inline]
    pub fn rollover_working_buffers(&mut self, trace: &mut CommitTrace) {
        self.carrier.clear_in_place();
        trace.clear_in_place();
        self.active_dwell_burst = 0;
        self.dwell_slot_written = false;
    }

    /// Native octave-turnstile transition driven strictly by an arriving folded inner-octave
    /// `TurnstileEvent` (`BetweenPacket` envelope witness).
    ///
    /// - If `event` is `None` or fails envelope integrity: returns `StepOutcome::BlockedByBoundary`
    ///   without mutating the outer node or closing the outer beat.
    /// - First valid folded arrival (when at `origin_vertex`) opens the outer beat (`+eps` on `ev.axis`).
    /// - Second valid folded arrival (when displaced from `origin_vertex`) hinges (`0_H`) and
    ///   closes the outer beat (`-eps` on `ev.axis`).
    pub fn step_octave_turnstile(
        &mut self,
        adm: &BoundaryAdmissibility,
        event: Option<&TurnstileEvent>,
        trace: &mut CommitTrace,
    ) -> StepOutcome {
        let Some(ev) = event else {
            self.blocked_steps += 1;
            return StepOutcome::BlockedByBoundary;
        };
        if !ev.envelope.verify_integrity() {
            self.blocked_steps += 1;
            return StepOutcome::BlockedByBoundary;
        }
        if self.vertex == self.origin_vertex {
            self.step_edge(adm, ev.axis, LocalContrast::Pos, trace)
        } else {
            let h = self.step_hinge(adm, HingeZero, trace);
            if h != StepOutcome::Committed {
                return h;
            }
            self.step_edge(adm, ev.axis, LocalContrast::Neg, trace)
        }
    }

    /// Admissibility-driven local `H1` step along `axis` carrying local contrast.
    ///
    /// Uses branchless bit-masking against `adm.adm_e4[axis]`. If `adm == 0`,
    /// vertex, carrier, incoming ancestry, and trace remain untouched.
    #[inline]
    pub fn step_edge(
        &mut self,
        adm: &BoundaryAdmissibility,
        axis: Q4Axis,
        contrast: LocalContrast,
        trace: &mut CommitTrace,
    ) -> StepOutcome {
        let mask = adm.adm_e4[axis.index()] & 1;
        if mask == 0 {
            self.blocked_steps += 1;
            return StepOutcome::BlockedByBoundary;
        }
        let prev_vertex = self.vertex;
        let next_bits = prev_vertex.bits() ^ (axis.bit() * mask);
        let next_vertex = Q4Vertex::from_bits(next_bits).unwrap();

        let dwell_m = self.active_dwell_burst;
        self.last_dwell_m = dwell_m;
        self.active_dwell_burst = 0;
        self.dwell_slot_written = false;

        self.vertex = next_vertex;
        self.incoming = IncomingEdge::Axis(axis);
        self.role = next_vertex.role_from_origin();
        self.cut += 1;

        let atom = CarrierAtom::Contrast(contrast);
        if !self.carrier.push(atom) {
            return StepOutcome::CapacityExhausted;
        }
        if !trace.push(CommitEvent {
            cut: self.cut,
            scope: self.scope,
            anchor: self.anchor,
            kind: CommitKind::EdgeStep,
            prev_vertex,
            vertex: next_vertex,
            incoming: self.incoming,
            atom,
            dwell_burst_len: dwell_m,
            cert_digest: 0,
        }) {
            return StepOutcome::CapacityExhausted;
        }
        StepOutcome::Committed
    }

    /// Admissibility-driven structural hinge entry (`0_H`, zero base vertex movement).
    #[inline]
    pub fn step_hinge(
        &mut self,
        adm: &BoundaryAdmissibility,
        _witness: HingeZero,
        trace: &mut CommitTrace,
    ) -> StepOutcome {
        if (adm.adm_hinge & 1) == 0 {
            self.blocked_steps += 1;
            return StepOutcome::BlockedByBoundary;
        }
        self.active_dwell_burst = 0;
        self.dwell_slot_written = false;
        self.cut += 1;
        let atom = CarrierAtom::HINGE;
        if !self.carrier.push(atom) {
            return StepOutcome::CapacityExhausted;
        }
        if !trace.push(CommitEvent {
            cut: self.cut,
            scope: self.scope,
            anchor: self.anchor,
            kind: CommitKind::HingeEntry,
            prev_vertex: self.vertex,
            vertex: self.vertex,
            incoming: self.incoming,
            atom,
            dwell_burst_len: 0,
            cert_digest: 0,
        }) {
            return StepOutcome::CapacityExhausted;
        }
        StepOutcome::Committed
    }

    /// Admissibility-driven additional dwell (`0_D`) with LIVE `xxxxx... is x`
    /// dwell collapse and **zero retained `CommitTrace` growth** (Task 05 Seam #1).
    ///
    /// - When `adm.adm_dwell == 0`, the dwell is blocked (`BlockedByBoundary`),
    ///   mutating neither carrier nor trace nor cut.
    /// - When `adm.adm_dwell == 1`, `10,000+` consecutive `0_D` dwells burn in
    ///   the scratch counter with `0` events appended to `CommitTrace` and at most
    ///   `1` collapsed `0_D` slot in `self.carrier`, while preserving exact `m`
    ///   burst multiplicity for `m in {0, 2}` read-only parity inspection on the
    ///   subsequent committed edge step.
    #[inline]
    pub fn step_dwell(
        &mut self,
        adm: &BoundaryAdmissibility,
        _witness: DwellZero,
        _trace: &mut CommitTrace,
    ) -> StepOutcome {
        if (adm.adm_dwell & 1) == 0 {
            self.blocked_steps += 1;
            return StepOutcome::BlockedByBoundary;
        }
        self.cut += 1;
        self.active_dwell_burst = self.active_dwell_burst.wrapping_add(1);
        let atom = CarrierAtom::DWELL;

        if !self.dwell_slot_written {
            if !self.carrier.push(atom) {
                return StepOutcome::CapacityExhausted;
            }
            self.dwell_slot_written = true;
        }
        StepOutcome::Committed
    }

    /// Execute one boundary-selected post-hinge continuation choice directly on the
    /// blind node, proving `adm(0_D) = 0` genuinely alters live trajectories.
    #[inline]
    pub fn step_post_hinge_choice(
        &mut self,
        adm: &BoundaryAdmissibility,
        choice: PostHingeChoice,
        axis: Q4Axis,
        trace: &mut CommitTrace,
    ) -> StepOutcome {
        match choice {
            PostHingeChoice::NegContrast => self.step_edge(adm, axis, LocalContrast::Neg, trace),
            PostHingeChoice::Dwell => self.step_dwell(adm, DwellZero, trace),
            PostHingeChoice::PosContrast => self.step_edge(adm, axis, LocalContrast::Pos, trace),
        }
    }

    /// Genuine `Fold↑`: bind current ordered carrier, vertices, incoming ancestry,
    /// and dwell witness into a tamper-evident `FoldedEnvelope` and record `FoldUp`.
    pub fn fold_up(&mut self, trace: &mut CommitTrace) -> Option<FoldedEnvelope> {
        self.cut += 1;
        let dwell_m = if self.active_dwell_burst > 0 {
            self.active_dwell_burst
        } else {
            self.last_dwell_m
        };
        let digest = FoldedEnvelope::compute_digest(
            self.scope,
            self.anchor,
            self.origin_vertex,
            self.vertex,
            self.incoming,
            self.cut,
            dwell_m,
            &self.carrier,
        );
        let env = FoldedEnvelope {
            scope: self.scope,
            anchor: self.anchor,
            origin_vertex: self.origin_vertex,
            end_vertex: self.vertex,
            incoming: self.incoming,
            fold_cut: self.cut,
            dwell_m,
            inner_carrier: self.carrier,
            cert_digest: digest,
        };
        if !trace.push(CommitEvent {
            cut: self.cut,
            scope: self.scope,
            anchor: self.anchor,
            kind: CommitKind::FoldUp,
            prev_vertex: self.origin_vertex,
            vertex: self.vertex,
            incoming: self.incoming,
            atom: CarrierAtom::HINGE,
            dwell_burst_len: dwell_m,
            cert_digest: digest,
        }) {
            return None;
        }
        Some(env)
    }

    /// Genuine lossless `Expose↓`: verify `FoldedEnvelope` integrity and unpack
    /// back to the byte-for-byte identical inner `OrderedCarrier` and vertex state.
    pub fn expose_down(
        &mut self,
        envelope: &FoldedEnvelope,
        trace: &mut CommitTrace,
    ) -> Option<OrderedCarrier> {
        if !envelope.verify_integrity() {
            return None;
        }
        self.cut += 1;
        self.origin_vertex = envelope.origin_vertex;
        self.vertex = envelope.end_vertex;
        self.incoming = envelope.incoming;
        self.role = envelope.end_vertex.role_from_origin();
        self.carrier = envelope.inner_carrier;
        self.last_dwell_m = envelope.dwell_m;
        self.active_dwell_burst = 0;
        self.dwell_slot_written = false;

        if !trace.push(CommitEvent {
            cut: self.cut,
            scope: self.scope,
            anchor: self.anchor,
            kind: CommitKind::ExposeDown,
            prev_vertex: envelope.origin_vertex,
            vertex: envelope.end_vertex,
            incoming: envelope.incoming,
            atom: CarrierAtom::HINGE,
            dwell_burst_len: envelope.dwell_m,
            cert_digest: envelope.cert_digest,
        }) {
            return None;
        }
        Some(envelope.inner_carrier)
    }
}

/// Canonical packed register state pair `(meta, carrier)` for apples-to-apples
/// Safe `afc-core` vs. Stratum-2 W^X `RX` register-kernel execution (`#[repr(C)]`
/// returned directly in `(rax, rdx)` under SysV AMD64 ABI).
///
/// Layout:
/// - `meta[3:0]`: `Q4Vertex` (`0..=15`)
/// - `meta[12:8]`: active ordered 2-bit trit carrier lane count (`0..=31`)
/// - `meta[23:16]`: live `0_D` dwell counter (`0..=255`, preserving `m in {0, 2}` parity)
/// - `carrier[61:0]`: up to 31 ordered 2-bit trit lanes (`00=0_D`, `01=+1`, `10=-1`, `11=0_H`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlindRegPair {
    pub meta: u64,
    pub carrier: u64,
}

impl BlindRegPair {
    pub const ZERO: Self = Self {
        meta: 0,
        carrier: 0,
    };

    #[inline]
    pub const fn from_parts(vertex: u8, len: u8, dwell_m: u8, carrier: u64) -> Self {
        let meta = ((vertex & 0x0F) as u64)
            | (((len & 0x1F) as u64) << 8)
            | ((dwell_m as u64) << 16);
        Self { meta, carrier }
    }

    #[inline]
    pub const fn vertex_bits(self) -> u8 {
        (self.meta & 0x0F) as u8
    }

    #[inline]
    pub const fn carrier_len(self) -> u8 {
        ((self.meta >> 8) & 0x1F) as u8
    }

    #[inline]
    pub const fn dwell_m(self) -> u8 {
        ((self.meta >> 16) & 0xFF) as u8
    }
}

pub const REG_STEP_POS: u64 = 0;
pub const REG_STEP_NEG: u64 = 1;
pub const REG_STEP_HINGE: u64 = 2;
pub const REG_STEP_DWELL: u64 = 3;

/// Encode atomic step op: `[1:0] = kind (0=Pos,1=Neg,2=Hinge,3=Dwell)`, `[3:2] = axis (0..3)`.
#[inline]
pub const fn encode_reg_step_op(kind: u64, axis: Q4Axis) -> u64 {
    (kind & 3) | ((axis.index() as u64) << 2)
}

/// Pack a `BoundaryAdmissibility` into the 6-bit register admissibility mask:
/// `bit 0..3 = e1..e4`, `bit 4 = 0_H`, `bit 5 = 0_D`.
#[inline]
pub const fn adm_mask_from_boundary(adm: &BoundaryAdmissibility) -> u64 {
    ((adm.adm_e4[0] & 1) as u64)
        | (((adm.adm_e4[1] & 1) as u64) << 1)
        | (((adm.adm_e4[2] & 1) as u64) << 2)
        | (((adm.adm_e4[3] & 1) as u64) << 3)
        | (((adm.adm_hinge & 1) as u64) << 4)
        | (((adm.adm_dwell & 1) as u64) << 5)
}

/// Safe `#![no_std]` `afc-core` register-word reference transition step (apples-to-apples
/// reference for Tier 0 / Tier 1 / Tier 2 W^X `RX` stateful kernels).
///
/// Mutates arbitrary `(vertex, carrier[0..31], len, dwell_m)` strictly gated by `adm_mask`:
/// - `adm_bit == 0` leaves `state` bit-for-bit unchanged.
/// - `EdgePos` / `EdgeNeg` execute identical branchless logic (`trit = kind + 1`), flipping
///   `vertex ^= 1 << axis` and writing lane `len` when `len < 31`.
/// - `Hinge` (`0_H`) clears `dwell_m` and writes `0b11` at lane `len` when `len < 31`.
/// - `Dwell` (`0_D`) increments `dwell_m` modulo 256 with `0` carrier growth.
#[inline]
pub const fn step_state_word_safe(
    state: BlindRegPair,
    step_op: u64,
    adm_mask: u64,
) -> BlindRegPair {
    let kind = step_op & 3;
    let axis = (step_op >> 2) & 3;
    let adm_slot = if kind < 2 {
        axis
    } else if kind == 2 {
        4
    } else {
        5
    };
    if ((adm_mask >> adm_slot) & 1) == 0 {
        return state;
    }

    let mut meta = state.meta;
    let mut carrier = state.carrier;
    if kind < 2 {
        meta ^= 1u64 << axis;
        let len = (meta >> 8) & 31;
        if len < 31 {
            let shift = len * 2;
            carrier = (carrier & !(3u64 << shift)) | ((kind + 1) << shift);
            meta += 256;
        }
    } else if kind == 2 {
        meta &= !0x00FF_0000u64;
        let len = (meta >> 8) & 31;
        if len < 31 {
            let shift = len * 2;
            carrier = (carrier & !(3u64 << shift)) | (3u64 << shift);
            meta += 256;
        }
    } else {
        let d = (((meta >> 16) & 0xFF) + 1) & 0xFF;
        meta = (meta & !0x00FF_0000u64) | (d << 16);
    }
    BlindRegPair { meta, carrier }
}

/// Safe `#![no_std]` `afc-core` DN02 window-clipping reference over an arbitrary 2-bit trit
/// register word (`M_LO_31 = 0x1555_5555_5555_5555`), returning
/// `plus | (minus << 8) | (P << 16) | (Q << 24)`.
#[inline]
pub const fn dn02_clip_word_safe(trit_word: u64, width: u64) -> u64 {
    const M_LO_31: u64 = 0x1555_5555_5555_5555;
    let lo = trit_word & M_LO_31;
    let hi = (trit_word >> 1) & M_LO_31;
    let plus = ((!hi) & lo).count_ones() as u64;
    let minus = ((!lo) & hi).count_ones() as u64;
    let active = plus + minus;
    let rho_w = if active > width { width } else { active };
    let p_val = 3 * rho_w;
    let q_val = 3 * (active - rho_w);
    plus | (minus << 8) | (p_val << 16) | (q_val << 24)
}

/// Hard upper bound on atomic steps per fused cut (`ops_len > MAX_FUSED_CUT_OPS` fails closed).
pub const MAX_FUSED_CUT_OPS: usize = 64;

/// Safe `#![no_std]` `afc-core` fused multi-step cut reference loop with explicit `ops_len`
/// bounds check (`ops.len() <= MAX_FUSED_CUT_OPS`), executing bit-identically to repeated
/// `step_state_word_safe` calls across any sequence of `+eps`, `-eps`, `0_H`, and `0_D`.
#[inline]
pub const fn step_fused_cut_safe(
    state: BlindRegPair,
    ops: &[u8],
    adm_mask: u64,
) -> Option<BlindRegPair> {
    if ops.len() > MAX_FUSED_CUT_OPS {
        return None;
    }
    let mut cur = state;
    let mut i = 0usize;
    while i < ops.len() {
        cur = step_state_word_safe(cur, ops[i] as u64, adm_mask);
        i += 1;
    }
    Some(cur)
}

/// Safe `#![no_std]` `afc-core` fused multi-step cut followed by inline DN02 window clip
/// (`width` active-window cap), returning `(final_state, packed_dn02_clip)`.
#[inline]
pub const fn step_fused_cut_and_dn02_safe(
    state: BlindRegPair,
    ops: &[u8],
    adm_mask: u64,
    width: u64,
) -> Option<(BlindRegPair, u64)> {
    match step_fused_cut_safe(state, ops, adm_mask) {
        Some(end) => {
            let clip = dn02_clip_word_safe(end.carrier, width);
            Some((end, clip))
        }
        None => None,
    }
}

/// Safe `#![no_std]` `afc-core` fused multi-word DN02 batch reference loop (`words.len() <= 64`),
/// accumulating the exact wrapping sum of packed DN02 clips across every word in the cut.
#[inline]
pub const fn fused_dn02_batch_safe(words: &[u64], width: u64) -> Option<u64> {
    if words.len() > MAX_FUSED_CUT_OPS {
        return None;
    }
    let mut acc = 0u64;
    let mut i = 0usize;
    while i < words.len() {
        acc = acc.wrapping_add(dn02_clip_word_safe(words[i], width));
        i += 1;
    }
    Some(acc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::q4::{AxisState, GradedQ4Cell, GradedQ4Route, OctaveRank};
    use crate::types::{ClosedWindow, HalfOpenWindow};

    #[test]
    fn admissibility_blocks_dwell_and_live_collapse_bounds_carrier() {
        let mut node_open = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(1));
        let mut trace_open = CommitTrace::new();
        let adm_open = BoundaryAdmissibility::UNIFORM_OPEN;

        assert_eq!(
            node_open.step_edge(&adm_open, Q4Axis::E1, LocalContrast::Pos, &mut trace_open),
            StepOutcome::Committed
        );
        assert_eq!(
            node_open.step_hinge(&adm_open, HingeZero, &mut trace_open),
            StepOutcome::Committed
        );
        // 5 consecutive 0_D dwells collapse live to 1 carrier slot while keeping exact burst = 5
        for _ in 0..5 {
            assert_eq!(
                node_open.step_dwell(&adm_open, DwellZero, &mut trace_open),
                StepOutcome::Committed
            );
        }
        assert_eq!(node_open.carrier.ledger_counts().dwell, 1);
        assert_eq!(node_open.active_dwell_burst, 5);

        // Now toggle adm_dwell = 0 on boundary ONLY -> BlindNode blocks dwell directly!
        let mut adm_blocked = BoundaryAdmissibility::UNIFORM_OPEN;
        adm_blocked.adm_dwell = 0;
        let mut node_blk = BlindNode::blank(ScopeId::new(2), OctalAnchor::new(2));
        let mut trace_blk = CommitTrace::new();
        assert_eq!(
            node_blk.step_edge(&adm_blocked, Q4Axis::E1, LocalContrast::Pos, &mut trace_blk),
            StepOutcome::Committed
        );
        assert_eq!(
            node_blk.step_hinge(&adm_blocked, HingeZero, &mut trace_blk),
            StepOutcome::Committed
        );
        assert_eq!(
            node_blk.step_dwell(&adm_blocked, DwellZero, &mut trace_blk),
            StepOutcome::BlockedByBoundary
        );
        assert_eq!(node_blk.carrier.ledger_counts().dwell, 0);
        assert_eq!(node_blk.blocked_steps, 1);
    }

    #[test]
    fn fold_up_and_expose_down_are_lossless_and_tamper_evident() {
        let mut node = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(7));
        let mut trace = CommitTrace::new();
        let adm = BoundaryAdmissibility::UNIFORM_OPEN;
        node.step_edge(&adm, Q4Axis::E2, LocalContrast::Pos, &mut trace);
        node.step_hinge(&adm, HingeZero, &mut trace);
        node.step_dwell(&adm, DwellZero, &mut trace);
        node.step_dwell(&adm, DwellZero, &mut trace);
        node.step_edge(&adm, Q4Axis::E2, LocalContrast::Neg, &mut trace);
        let original = node.carrier;

        let mut env = node.fold_up(&mut trace).unwrap();
        assert!(env.verify_integrity());

        let mut receiver = BlindNode::blank(ScopeId::new(1), OctalAnchor::new(7));
        let mut recv_trace = CommitTrace::new();
        let unpacked = receiver.expose_down(&env, &mut recv_trace).unwrap();
        assert_eq!(unpacked, original);
        assert_eq!(receiver.last_dwell_m, 2);

        // Tamper with inner carrier -> Expose↓ refuses fail-closed!
        env.inner_carrier = original.mirror();
        assert!(!env.verify_integrity());
        assert!(receiver.expose_down(&env, &mut recv_trace).is_none());
    }

    #[test]
    fn ordered_carrier_and_graded_q4_preserved() {
        let a = OrderedCarrier::from_slice(&[CarrierAtom::POS, CarrierAtom::HINGE, CarrierAtom::NEG])
            .unwrap();
        let b = OrderedCarrier::from_slice(&[CarrierAtom::NEG, CarrierAtom::HINGE, CarrierAtom::POS])
            .unwrap();
        assert_ne!(a, b);
        assert_eq!(a.ledger_counts(), b.ledger_counts());
        assert_eq!(a.mirror(), b);

        let mut grades = [0u32; 5];
        for code in 0..81u8 {
            let cell = GradedQ4Cell::from_code(code).unwrap();
            assert_eq!(cell.to_code(), code);
            assert_eq!(GradedQ4Cell::decode_u8(cell.encode_u8()), Some(cell));
            grades[cell.grade() as usize] += 1;
        }
        assert_eq!(grades, [16, 32, 24, 8, 1]);

        let c0 = GradedQ4Cell::new([AxisState::Free, AxisState::Zero, AxisState::One, AxisState::Free]);
        let route = GradedQ4Route::new(
            [c0, c0, c0, c0, c0, c0],
            OctaveRank::new(5).unwrap(),
            IncomingEdge::Axis(Q4Axis::E3),
            BoundaryRole::BetweenH1,
        );
        assert_eq!(
            GradedQ4Route::decode_payload_u48(route.encode_payload_u48(), route.rank, route.incoming, route.role),
            Some(route)
        );
        assert_eq!(ClosedWindow::new(1, 4).unwrap().width(), 4);
        assert_eq!(HalfOpenWindow::new(1, 4).unwrap().width(), 3);
    }
}
