//! `squirmd` spike stub. See docs/FLEET.md for the real design.
//!
//! Planned shape (all TODO):
//!   * ed25519 device identity in the OS keyring (0600 file fallback).
//!   * Outbound-only WSS to the hub via `squirm-net` (D9: never listens).
//!   * Executes through the *existing* `squirm-agent` + `squirm-policy` gate;
//!     `Message::Command` is just another `RequestOrigin` (D10).
//!   * Modes mirror|delegated|headless are read from local config only.

fn main() {
    println!(
        "squirmd (spike stub) — protocol v{}",
        fleet_proto::PROTOCOL_VERSION
    );
    println!("not implemented; see docs/FLEET.md and experiments/fleet/README.md");
    std::process::exit(1);
}
