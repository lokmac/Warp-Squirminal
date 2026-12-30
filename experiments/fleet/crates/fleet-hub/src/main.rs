//! `squirm-hub` spike stub. See docs/FLEET.md for the real design.
//!
//! Planned shape (all TODO — this stub only proves the workspace and the
//! protocol crate compile together):
//!   * WSS listener on a loopback/overlay address via `squirm-net` (PQ TLS).
//!   * Device registry (SQLite): pairing codes → device keys.
//!   * Relay: route `Message::Command` from console to device, events and
//!     `ApprovalRequest`s back. Never executes anything (D8).
//!   * Static web console from `web/`.
//!   * Hash-chained audit log.

fn main() {
    println!(
        "squirm-hub (spike stub) — protocol v{}",
        fleet_proto::PROTOCOL_VERSION
    );
    println!("not implemented; see docs/FLEET.md and experiments/fleet/README.md");
    std::process::exit(1);
}
