#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

//! Stratum 0: Blind AFC Core (`afc-core`).
//!
//! Strictly `#![no_std]`, zero `alloc`, zero `unsafe`, zero floating-point
//! arithmetic, zero PRNGs, zero higher-stratum motif types, and zero
//! count-rebuilt carrier reconstruction.

pub mod between;
pub mod carrier;
pub mod dps;
pub mod fabric;
pub mod mem_store_types;
pub mod q4;
pub mod t3b;
pub mod types;

pub use between::{
    BetweenChannel, BetweenError, BetweenPacket, OwnerIsolationError, SelfOwner,
};
pub use carrier::{
    require_ordered_carrier, CarrierAtom, CarrierCounts, OrderedCarrier, RelationBinding,
    MAX_CARRIER_LEN,
};
pub use dps::{
    DpsArena, DpsError, DpsRetainedCell, OwnerWriteCap, RetainedHandle, ScratchHandle,
    ScratchToken, DPS_MAX_RETAINED_CELLS, DPS_SCRATCH_SLOTS,
};
pub use fabric::{
    adm_mask_from_boundary, dn02_clip_word_safe, encode_reg_step_op, fused_dn02_batch_safe,
    step_fused_cut_and_dn02_safe, step_fused_cut_safe, step_state_word_safe, BlindNode,
    BlindRegPair, BoundaryAdmissibility, CommitEvent, CommitKind, CommitTrace, FoldedEnvelope,
    PostHingeChoice, StepOutcome, TurnstileEvent, MAX_FUSED_CUT_OPS, MAX_TRACE_EVENTS,
    REG_STEP_DWELL, REG_STEP_HINGE, REG_STEP_NEG, REG_STEP_POS,
};
pub use mem_store_types::{
    accept_relational_store_envelope, return_mem_extent_token, BetweenMemPort, BetweenStorePort,
    MemControlError, MemExtentToken, StoreBeatEnvelope, StoreControlError, StoreSpillAck,
};
pub use q4::{
    AxisState, DirectedQ4State, GradedQ4Cell, GradedQ4Route, IncomingEdge, OctaveRank, Q4Axis,
    Q4Vertex, NESTED_OCTAVE_LEVELS,
};
pub use t3b::{
    require_committed_cell, AdapterFrame, CommittedCell, T3bEntry, T3bMaskOverlay, T3bTrie,
    T3B_COMPACTION_NODE_CAP, T3B_MAX_ENTRIES, T3B_MAX_RADIX_DEPTH,
};
pub use types::{
    BoundaryRole, ClosedWindow, DwellZero, FibreZero, HalfOpenWindow, HingeZero, LocalContrast,
    Null, OctalAnchor, ScopeId,
};
