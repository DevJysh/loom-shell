//! `loom-shell` — Main session entrypoint coordinating `loom-accel` and `loom-qs`.

use loom_core::DEFAULT_PALETTE;
use loom_qs::RuntimeConfig;

fn main() {
    let config = RuntimeConfig::default();
    let version = env!("CARGO_PKG_VERSION");
    let bar_edge = config.bar_edge;
    let style = config.style;
    println!("loom-shell {version} (bar={bar_edge}, style={style}, palette={DEFAULT_PALETTE})");
}
