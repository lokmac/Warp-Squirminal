//! squirminal — Warp Squirminal GUI front-end.
//!
//! The wgpu-rendered block UI (Wayland and X11, KDE and GNOME) is the main
//! build target of the coming alphas. This entrypoint already honours the
//! shared contract: config loading, endpoint probe, and the version banner.

use squirm_config::SquirmConfig;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[tokio::main]
async fn main() {
    println!("Warp Squirminal v{VERSION} — terminal squirminal, now with feelings.");
    println!("(GUI scaffold: the wgpu block renderer lands in a later alpha.)");

    let cfg = match SquirmConfig::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config: {e}");
            std::process::exit(1);
        }
    };

    if cfg.provider.base_url.is_empty() {
        println!(
            "No [provider] base_url configured — see squirm-config docs or docs/ARCHITECTURE.md."
        );
        println!("Nothing has been sent anywhere. That is a feature.");
        return;
    }

    match squirm_ai::Client::from_config(&cfg) {
        Ok(client) => match client.list_models().await {
            Ok(models) => println!(
                "endpoint OK — {} model(s) visible, default: {}",
                models.len(),
                client.model()
            ),
            Err(e) => eprintln!("endpoint unreachable: {e}"),
        },
        Err(e) => eprintln!("client init failed: {e}"),
    }
}
