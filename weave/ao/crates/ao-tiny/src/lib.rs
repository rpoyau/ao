#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

//! Stratum 1 Frontend: Functionless Native a|Omega Lexer, Parser & Static Firewall (`ao-tiny`).
//!
//! Supports canonical Unicode a|Omega notation with 1:1 ASCII lexer aliases.
//! Enforces parse-time and static fail-closed firewalls:
//! - D1 / G3: bans `rule`, `yield`, `let`, `id(args)`, implicit `main`, `if`/`else`/`for`/`while`.
//! - D3 / C04 = 204: bans `arg`, `at_word`, `stride`, and positional indexing `xs[i]`.
//! - D2 / G5: bans byte offsets, lane widths, host encodings, and opcodes above `BETWEEN`.
//! - G2 / V04 = 304: bans passive `observe` targets from re-entering any source expression.
//! - G4 / D05-D07: bans surplus-only emission without a linear single-use permit and bans double-spend.
//! - Strict type & window firewalls: bans `Null -> 0_H` coercion, `ClosedWindow` in `delta-bip`,
//!   model evaluation before prefix admission, and same-step retention/response.

pub mod ast;
pub mod distinction;
pub mod error;
pub mod firewall;
pub mod inventory;
pub mod lexer;
pub mod parser;
pub mod topology;
pub mod wiring;

pub use ast::{
    AdmTarget, ArenaWriteDecl, BareMetalProbeDecl, BoundaryDecl, BypassDecl, CarrierDecl,
    CausalDecl, CtlDecl, CurlLoopDecl, DocBlock, ElasticMemDecl, FrgLinkDecl, FusedCutDecl,
    HwJitDecl, InjectDecl, LiveHwLoopDecl, MountDecl, MulticoreMeshDecl, ObserveDecl, OwnerDecl,
    PermitDecl, Program, QueryDecl, QueryKind, RebalanceDecl, ResonateArm, ResonateDecl,
    RespoolDecl, RetainRefDecl, ScopeDecl, SettleDecl, Stmt, StoreBeatDecl, UnspoolDecl, WalkDecl,
    WalkStep, WindowDecl, WindowKind,
};
pub use error::{AoError, ErrorCode, Span};
pub use firewall::verify_program;
pub use lexer::{lex, Token, TokenKind};
pub use parser::parse_str;

/// Parse and statically verify an `.ao` source program end-to-end.
pub fn parse_and_check(src: &str) -> Result<Program, AoError> {
    let tokens = lex(src)?;
    let program = parser::parse_tokens(&tokens)?;
    firewall::verify_program(&program)?;
    Ok(program)
}
pub mod shells;
