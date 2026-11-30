//! Agent-based economy simulator library.
//!
//! Modules:
//!   - [`agents`]: households and firms
//!   - [`config`]: simulation parameters
//!   - [`economy`]: market clearing and the tick loop
//!   - [`metrics`]: distribution measures (Gini)
//!   - [`report`]: console reporting
//!   - [`rng`]: xorshift64* random source
//!   - [`wasm`]: C-ABI interface for controlling a simulation from
//!     WebAssembly hosts (JavaScript)

pub mod agents;
pub mod config;
pub mod economy;
pub mod metrics;
pub mod report;
pub mod rng;
pub mod wasm;

#[cfg(test)]
mod tests;
