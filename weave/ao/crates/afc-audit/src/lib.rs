#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

//! Zero-cheat end-to-end verifier (`afc-audit`) executing real `.ao` fixtures
//! through `ao-tiny -> afc-core / ao-runtime -> aod-observe`, plus automated
//! `rustc` compile-fail type firewall tests (20/20), static crate purity audits,
//! and the PERF-01 64-call mixed-input A/B/B/A benchmark harness.

pub mod gates;
pub mod gates_t08a;
pub mod gates_t08b;
pub mod perf;
pub mod perf_t08a;
pub mod perf_t08b;
pub mod runner;

pub use gates::{run_all_gates, AcceptanceReport, GateOutcome};
pub use perf::{run_perf01_harness, Perf01Report};
pub use perf_t08b::{run_t08b_mem_store_perf, T08bMemStorePerfSummary};
