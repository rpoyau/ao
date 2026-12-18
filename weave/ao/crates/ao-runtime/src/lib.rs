#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

//! Stratum 1/2 Live Plan 9 / Inferno Contained Runtime & Boundary-Hit Rebalancing (`ao-runtime`).
//!
//! Strictly `#![forbid(unsafe_code)]`, zero floating-point arithmetic, zero `aod::sys`
//! ambient syscalls, std-only. Implements:
//! - Private mounted Plan 9 / Inferno namespaces (`/ctl`, `/between/*`, `/observe/*`, `/chamber`)
//! - Live in-place `/ctl` admissibility toggling (`adm = 0 -> 1 -> 0 -> 1`) on ONE continuously
//!   running multi-owner chamber without reinstantiating `SelfOwner`s
//! - Bounded move-only SPSC `/between/inject` rings with backpressure
//! - Reversible static `unspool` / permit-gated `respool` byte-to-carrier codecs
//! - Interposed outer containment shells with outer kill-switch clamping and bypass denial
//! - Continuous cut `k -> k+1` boundary-hit rebalancing (`Q^D`, `r_e -> J_{k+1}`, `SheddicPath`,
//!   `Fold↑ Lift -> Close`).

pub mod mapped;
pub mod multi_beat_mem;
pub mod multicore_mesh;
pub mod namespace;
pub mod rebalance;

pub use multi_beat_mem::{
    run_elastic_mem_four_regimes, run_slower_beat_store_session, ElasticMemConfig, ElasticMemPhase,
    ElasticMemRegimeReport, SlowerBeatStoreConfig, SlowerBeatStoreSessionReport,
};
pub use multicore_mesh::{
    run_deterministic_cut_epoch_mesh, run_live_physical_asymmetric_mesh,
    DeterministicEpochMeshReport, FlatMeshPacket, LivePhysicalMeshReport, LockFreeSpscChannel,
    MeshSpscConsumer, MeshSpscProducer,
};
pub use namespace::{
    respool_adapter_frames_with_permit, respool_bytes_with_permit, run_continuous_rollover_session,
    run_fused_cut_chamber_batch, run_rollover_observed, unspool_bytes_to_adapter_frames,
    unspool_bytes_to_carriers, ContinuousRolloverReport, FusedChamberBatchReport,
    InterposedContainmentShell, LiveChamber, LiveCycleSnapshot, MountTable, NamespaceError,
    RuntimePermit, SpscBetweenRing,
};
pub use rebalance::{
    measure_not_self_leaks, run_rebalance_session, run_rebalance_session_with_not_self,
    run_streaming_collision_workload, run_streaming_observed, step_flow_rebalance,
    try_step_flow_rebalance, ArithmeticError, CutFailure, ExactFrac, LiftLink, NotSelfSnapshot,
    RebalanceConfig, RebalanceCutRecord, RebalanceSessionReport, SheddicCursor, SheddicPath,
    StoppedCut, StreamingWorkloadReport,
};
pub mod relations;
pub mod loop_ir;
pub mod motion;
pub mod basis;
pub mod loops;
pub mod coincident;
