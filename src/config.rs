// config.rs

use std::path::PathBuf;

// Strategy parameters
pub const ENTRY_START_SECS_LEFT: u64 = 290; // skip first ~10s
pub const ENTRY_END_SECS_LEFT: u64 = 210; // first 90s only
pub const FORCE_EXIT_SECS_LEFT: u64 = 60; // last 60s

pub const EDGE_THRESHOLD: f64 = 0.06; // 6 cents
pub const PROFIT_TAKE_DELTA: f64 = 0.03; // 3 cents

// Simulation constraints
pub const POLY_LATENCY_MS: u64 = 200; // miliseconds, p90
pub const SIMULATION_SECONDS: u64 = 2400; // seconds, 15 min = 900 s

// Trading constraints
pub const MIN_HOLD_SECS: u64 = 10;
pub const MIN_LIMIT_SHARES: u32 = 10; // min shares for crypto is 5
pub const MIN_BUY_NOTIONAL_USD: f64 = 10.0;

// Logging
pub fn log_path() -> PathBuf {
    PathBuf::from("trade_log.txt")
}
