//! AST for functionless native a|Omega 2.0 scopes, boundaries, walks, and read-only observers.

use afc_core::{
    BoundaryRole, CarrierAtom, ClosedWindow, HalfOpenWindow, LocalContrast, Q4Axis,
};

use crate::error::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocBlock {
    pub span: Span,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub docs: Vec<DocBlock>,
    pub scopes: Vec<ScopeDecl>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDecl {
    pub name: String,
    pub anchor_name: String,
    pub role: BoundaryRole,
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmTarget {
    Axis(Q4Axis),
    Hinge,
    Dwell,
    PosEps,
    NegEps,
    Link(String, String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryEntry {
    pub is_weight: bool,
    pub target: AdmTarget,
    pub boundary_name: String,
    pub value: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryDecl {
    pub name: String,
    pub entries: Vec<BoundaryEntry>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarrierDecl {
    pub name: String,
    pub atoms: Vec<CarrierAtom>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalkStep {
    Edge {
        contrast: LocalContrast,
        axis: Q4Axis,
    },
    Hinge,
    Dwell,
    FoldUp,
    ExposeDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerDecl {
    pub name: String,
    pub scope_id: u32,
    pub anchor_id: u64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkDecl {
    pub name: String,
    pub owner: Option<String>,
    pub boundary: String,
    pub lineage_id: u32,
    pub start_cut: i64,
    pub steps: Vec<WalkStep>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Closed(ClosedWindow),
    HalfOpen(HalfOpenWindow),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowDecl {
    pub name: String,
    pub is_contact: bool,
    pub window: WindowKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CausalDecl {
    pub k_contact: i64,
    pub k_retain: i64,
    pub k_response: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmitPrefixDecl {
    pub name: String,
    pub cut: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrgLinkDecl {
    pub name: String,
    pub left_node: String,
    pub right_node: String,
    pub adm: i64,
    pub weight: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermitDecl {
    pub name: String,
    pub issue_id: u64,
    pub owner: String,
    pub lineage: u64,
    pub burden: i64,
    pub cut: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettleDecl {
    pub packet_name: String,
    pub permit_name: Option<String>,
    pub surplus_only: bool,
    pub surplus: i64,
    pub from_clip_walk: Option<String>,
    pub clip_width: Option<i64>,
    pub grant: Option<i64>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveDecl {
    pub sink_name: String,
    pub source_expr: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResonateArm {
    pub pattern: Vec<CarrierAtom>,
    pub offer_target: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResonateDecl {
    pub carrier_ref: String,
    pub arms: Vec<ResonateArm>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Ident(String),
    Int(i64),
    Window(WindowKind),
    Atom(CarrierAtom),
    NullLit,
    Role(BoundaryRole),
    IntList(Vec<i64>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedField {
    pub key: String,
    pub value: FieldValue,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryKind {
    Query, // ?
    Audit, // !
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryDecl {
    pub kind: QueryKind,
    pub op: String,
    pub fields: Vec<NamedField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountDecl {
    pub path: String,
    pub target: String,
    pub is_bind: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtlDecl {
    pub path: String,
    pub key: String,
    pub value: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectDecl {
    pub path: String,
    pub capacity: usize,
    pub burst: usize,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebalanceDecl {
    pub name: String,
    pub window: i64,
    pub c_close: i64,
    pub endo_cap: i64,
    pub redir_cap: i64,
    pub between_adm: i64,
    pub gain: i64,
    pub period: i64,
    pub ring_capacity: usize,
    pub burst: usize,
    pub incoming: Vec<i64>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurlLoopDecl {
    pub name: String,
    pub boundary: String,
    pub axis: Q4Axis,
    pub cycles: usize,
    pub dwell_m: usize,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnspoolDecl {
    pub name: String,
    pub payload_seed: i64,
    pub payload_len: usize,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespoolDecl {
    pub name: String,
    pub from_unspool: String,
    pub permit_name: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainRefDecl {
    pub scratch_epoch: i64,
    pub current_epoch: i64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArenaWriteDecl {
    pub caller: String,
    pub target: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BypassDecl {
    pub path: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetDecl {
    pub profile: String,
    pub wx_mode: String,
    pub opcode: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct T3bInsertDecl {
    pub source_kind: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctaveCloseDecl {
    pub packet_ref: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarrierFromCountsDecl {
    pub counts_ref: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwJitDecl {
    pub name: String,
    pub caps_profile: String,
    pub requested_tier: String,
    pub promote_max_rho_d: i64,
    pub demote_min_rho_d: i64,
    pub min_confirm_beats: u32,
    pub rapl_source: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FusedCutDecl {
    pub name: String,
    pub tier: String,
    pub ops_len: usize,
    pub jump_target: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveHwLoopDecl {
    pub name: String,
    pub caps_profile: String,
    pub ctl_check: String,
    pub promote_max_rho_d: i64,
    pub demote_min_rho_d: i64,
    pub min_confirm_beats: u32,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BareMetalProbeDecl {
    pub name: String,
    pub landlock_mode: String,
    pub rapl_mode: String,
    pub kit_offline: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MulticoreMeshDecl {
    pub name: String,
    pub cores: usize,
    pub cuts: usize,
    pub packets_per_open_cut: usize,
    pub causal_mode: String,
    pub sync_kind: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElasticMemDecl {
    pub name: String,
    pub mount_path: String,
    pub ctl_path: String,
    pub baseline_extents: usize,
    pub burst_extents: usize,
    pub grow_high_folds: u32,
    pub shrink_low_folds: u32,
    pub cooldown_beats: u32,
    pub compaction_keys: usize,
    pub compaction_node_cap: usize,
    pub force_grow_when_clamped: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreBeatDecl {
    pub name: String,
    pub mount_path: String,
    pub ctl_path: String,
    pub observe_path: String,
    pub surface_mode: String,
    pub min_residency_beats: u32,
    pub spill_high_folds: u32,
    pub recall_low_folds: u32,
    pub cold_envelopes: usize,
    pub oscillation_beats: usize,
    pub write_budget_blocks: u64,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Owner(OwnerDecl),
    Boundary(BoundaryDecl),
    Carrier(CarrierDecl),
    Walk(WalkDecl),
    Window(WindowDecl),
    Causal(CausalDecl),
    AdmitPrefix(AdmitPrefixDecl),
    FrgLink(FrgLinkDecl),
    Permit(PermitDecl),
    Settle(SettleDecl),
    Observe(ObserveDecl),
    Resonate(ResonateDecl),
    Mount(MountDecl),
    Ctl(CtlDecl),
    Inject(InjectDecl),
    Rebalance(RebalanceDecl),
    CurlLoop(CurlLoopDecl),
    Unspool(UnspoolDecl),
    Respool(RespoolDecl),
    RetainRef(RetainRefDecl),
    ArenaWrite(ArenaWriteDecl),
    Bypass(BypassDecl),
    Target(TargetDecl),
    T3bInsert(T3bInsertDecl),
    OctaveClose(OctaveCloseDecl),
    CarrierFromCounts(CarrierFromCountsDecl),
    HwJit(HwJitDecl),
    FusedCut(FusedCutDecl),
    LiveHwLoop(LiveHwLoopDecl),
    BareMetalProbe(BareMetalProbeDecl),
    MulticoreMesh(MulticoreMeshDecl),
    ElasticMem(ElasticMemDecl),
    StoreBeat(StoreBeatDecl),
    Query(QueryDecl),
}
