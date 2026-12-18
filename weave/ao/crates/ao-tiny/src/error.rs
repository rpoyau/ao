//! Fail-closed diagnostic types with 1-based Unicode scalar coordinates.

use core::fmt;

/// 1-based line and column coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub const fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// Canonical fail-closed diagnostic codes covering D1-D3, G2-G5, V04=304, C04=204.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    FloatForbidden,
    ControlConstructForbidden,
    FunctionCallForbidden,
    ImplicitMainForbidden,
    PositionalAccessForbidden,
    IndexForbiddenC04,
    RepresentationLeakD2G5,
    NullToHingeCoercion,
    ClosedWindowInDeltaBip,
    HalfOpenWindowInContact,
    ModelBeforeAdmission,
    CausalOrderViolation,
    ObserveReentryV04,
    SurplusOnlyEmitForbidden,
    DuplicatePermitConsumption,
    UnknownPermit,
    V05ScratchEscape,
    AmbientHostSyscallForbidden,
    UnpermittedRespool,
    CrossOwnerArenaWrite,
    InterposedBypassForbidden,
    WxRwxPageForbidden,
    JitForbiddenOpcode,
    RawAdapterFrameToT3b,
    OctaveBypassWithoutPacket,
    CountRebuiltCarrierForgery,
    UnexposedHwCap,
    UnmountedHwNotSelf,
    FusedJumpOutOfBounds,
    FusedOpsOobLength,
    LiveHwBypassCtl,
    SharedMutexCrossSelfForbidden,
    StoreByteLbaLeakAboveBetween,
    UnmountedMemBypassForbidden,
    SyntaxError,
    UnexpectedToken,
    UnclosedDelimiter,
    UnknownSymbol,
    CapacityExhausted,
    SheddicFailure,
}

impl ErrorCode {
    pub const fn gate_tag(self) -> &'static str {
        match self {
            Self::FloatForbidden => "E_FLOAT_FORBIDDEN",
            Self::ControlConstructForbidden => "D1_G3_CONTROL_FORBIDDEN",
            Self::FunctionCallForbidden => "D1_G3_CALL_FORBIDDEN",
            Self::ImplicitMainForbidden => "D1_G3_IMPLICIT_MAIN_FORBIDDEN",
            Self::PositionalAccessForbidden => "D3_POSITIONAL_FORBIDDEN",
            Self::IndexForbiddenC04 => "C04_204_INDEX_FORBIDDEN",
            Self::RepresentationLeakD2G5 => "D2_G5_REPRESENTATION_LEAK",
            Self::NullToHingeCoercion => "TYPE_NULL_TO_HINGE_FORBIDDEN",
            Self::ClosedWindowInDeltaBip => "WINDOW_CLOSED_IN_DELTA_BIP",
            Self::HalfOpenWindowInContact => "WINDOW_HALF_OPEN_IN_CONTACT",
            Self::ModelBeforeAdmission => "FRG_MODEL_BEFORE_ADMISSION",
            Self::CausalOrderViolation => "FRG_CAUSAL_ORDER_VIOLATION",
            Self::ObserveReentryV04 => "V04_304_OBSERVE_REENTRY",
            Self::SurplusOnlyEmitForbidden => "G4_SURPLUS_ONLY_EMIT_FORBIDDEN",
            Self::DuplicatePermitConsumption => "G4_DUPLICATE_PERMIT_CONSUMPTION",
            Self::UnknownPermit => "G4_UNKNOWN_PERMIT",
            Self::V05ScratchEscape => "V05_305_SCRATCH_ESCAPE",
            Self::AmbientHostSyscallForbidden => "E_AMBIENT_SYSCALL_FORBIDDEN",
            Self::UnpermittedRespool => "G4_UNPERMITTED_RESPOOL",
            Self::CrossOwnerArenaWrite => "ISOLATION_CROSS_OWNER_ARENA_WRITE",
            Self::InterposedBypassForbidden => "CONTAINMENT_INTERPOSED_BYPASS",
            Self::WxRwxPageForbidden => "WX_320_RWX_PAGE_FORBIDDEN",
            Self::JitForbiddenOpcode => "JIT_321_FORBIDDEN_OPCODE",
            Self::RawAdapterFrameToT3b => "T3B_322_RAW_ADAPTER_FRAME_FORBIDDEN",
            Self::OctaveBypassWithoutPacket => "TURNSTILE_323_OCTAVE_BYPASS_FORBIDDEN",
            Self::CountRebuiltCarrierForgery => "CARRIER_324_COUNT_REBUILT_FORGERY",
            Self::UnexposedHwCap => "E_UNEXPOSED_HW_CAP",
            Self::UnmountedHwNotSelf => "E_UNMOUNTED_HW_NOT_SELF",
            Self::FusedJumpOutOfBounds => "FUSED_327_UNBOUNDED_JUMP",
            Self::FusedOpsOobLength => "FUSED_328_OPS_OOB_LENGTH",
            Self::LiveHwBypassCtl => "HW_329_LIVE_CTL_BYPASS",
            Self::SharedMutexCrossSelfForbidden => "MC_330_SHARED_MUTEX_CROSS_SELF",
            Self::StoreByteLbaLeakAboveBetween => "STORE_331_BYTE_LBA_LEAK",
            Self::UnmountedMemBypassForbidden => "MEM_332_UNMOUNTED_OR_CLAMPED_BYPASS",
            Self::SyntaxError => "PARSE_SYNTAX_ERROR",
            Self::UnexpectedToken => "PARSE_UNEXPECTED_TOKEN",
            Self::UnclosedDelimiter => "LEX_UNCLOSED_DELIMITER",
            Self::UnknownSymbol => "LEX_UNKNOWN_SYMBOL",
            Self::CapacityExhausted => "EXEC_CAPACITY_EXHAUSTED",
            Self::SheddicFailure => "EXEC_SHEDDIC_FAILURE",
        }
    }

    pub const fn numeric_gate(self) -> u16 {
        match self {
            Self::IndexForbiddenC04 => 204,
            Self::ObserveReentryV04 => 304,
            Self::V05ScratchEscape => 305,
            Self::AmbientHostSyscallForbidden => 310,
            Self::UnpermittedRespool => 314,
            Self::CrossOwnerArenaWrite => 315,
            Self::InterposedBypassForbidden => 316,
            Self::WxRwxPageForbidden => 320,
            Self::JitForbiddenOpcode => 321,
            Self::RawAdapterFrameToT3b => 322,
            Self::OctaveBypassWithoutPacket => 323,
            Self::CountRebuiltCarrierForgery => 324,
            Self::UnexposedHwCap => 325,
            Self::UnmountedHwNotSelf => 326,
            Self::FusedJumpOutOfBounds => 327,
            Self::FusedOpsOobLength => 328,
            Self::LiveHwBypassCtl => 329,
            Self::SharedMutexCrossSelfForbidden => 330,
            Self::StoreByteLbaLeakAboveBetween => 331,
            Self::UnmountedMemBypassForbidden => 332,
            Self::RepresentationLeakD2G5 => 205,
            Self::ControlConstructForbidden
            | Self::FunctionCallForbidden
            | Self::ImplicitMainForbidden => 201,
            Self::PositionalAccessForbidden => 203,
            Self::FloatForbidden => 202,
            Self::NullToHingeCoercion => 210,
            Self::ClosedWindowInDeltaBip | Self::HalfOpenWindowInContact => 211,
            Self::ModelBeforeAdmission | Self::CausalOrderViolation => 212,
            Self::SurplusOnlyEmitForbidden
            | Self::DuplicatePermitConsumption
            | Self::UnknownPermit => 214,
            Self::SyntaxError
            | Self::UnexpectedToken
            | Self::UnclosedDelimiter
            | Self::UnknownSymbol
            | Self::CapacityExhausted
            | Self::SheddicFailure => 200,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AoError {
    pub stage: &'static str,
    pub code: ErrorCode,
    pub span: Span,
    pub message: String,
}

impl AoError {
    pub fn new(stage: &'static str, code: ErrorCode, span: Span, message: impl Into<String>) -> Self {
        Self {
            stage,
            code,
            span,
            message: message.into(),
        }
    }

    pub fn gate_fail_line(&self) -> String {
        format!(
            "GATE_FAIL stage={} gate={} code={} line={} col={} detail={}",
            self.stage,
            self.code.numeric_gate(),
            self.code.gate_tag(),
            self.span.line,
            self.span.col,
            self.message
        )
    }
}

impl fmt::Display for AoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.gate_fail_line())
    }
}

impl std::error::Error for AoError {}
