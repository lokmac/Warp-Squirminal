# Warp Squirminal

> *"terminal squirminal"* — yes, on purpose.

An open-source, agent-developed terminal in the spirit of
[Warp](https://github.com/warpdotdev/Warp), rebuilt so **all AI runs against
your own OpenAI-compatible endpoint** — Ollama, vLLM, llama.cpp, LM Studio,
LiteLLM, LocalAI, or any router on your LAN. No account. No telemetry. No
vendor cloud. The terminal is local; inference is whatever you point it at.

**Status: `v0.1.0-alpha.1` — foundations.** All releases are pre-release
alphas. See [docs/VERSIONING.md](docs/VERSIONING.md).

## What's here today

* A Rust workspace: config, terminal core (block model + `!`//`/` input
  modes), OpenAI-compatible AI client, agent loop skeleton, and a policy
  engine that makes every `sudo` request **show you the readable command and
  a justification before anything runs** ([docs/SUDO_UX.md](docs/SUDO_UX.md)).
* `squirm-tui` — a full-page terminal UI twin of the planned GUI, same
  shortcuts: plain input = shell, `!` = command mode, `/` = agent mode.
* `squirm` — GUI entrypoint (wgpu block renderer lands in a later alpha).
* Post-quantum-ready transport: TLS 1.3 with hybrid **X25519 + ML-KEM-768**
  key exchange, plaintext refused beyond loopback
  ([docs/SECURITY.md](docs/SECURITY.md)).
* Support targets: Nobara, Fedora, Debian, macOS, with a 10-year rolling
  window tied to distro support ([docs/SUPPORT_POLICY.md](docs/SUPPORT_POLICY.md)).

## Installing

Alpha pre-releases ship `.deb` and `.rpm` files (plus source tarball) on the
[releases page](https://github.com/lokmac/Warp-Squirminal/releases) — built
by CI on every tag:

```sh
# Debian / Ubuntu
sudo dpkg -i squirm_*_amd64.deb && sudo apt -f install
# Fedora / Nobara
sudo dnf install ./squirm-*.rpm
```

Homebrew: formula is prepared (`packaging/homebrew/squirm.rb`); the tap
goes live once its repo exists — see [docs/PACKAGING.md](docs/PACKAGING.md).
Both binaries land in one package: `squirm-tui` (the working full-page TUI)
and `squirm` (GUI entrypoint, scaffold until the renderer lands).

## Building from source (developer workflow)

Needs a Rust toolchain (`rustup` — that's the only prerequisite):

```sh
cargo build --release      # binaries: target/release/squirm, squirm-tui
cargo test --workspace     # policy/net/terminal/config tests
```

`cargo run -p squirm-tui` is just the dev shortcut for "build then run" —
never the intended user experience.

Point it at your inference endpoint in `~/.config/squirm/squirm.toml`:

```toml
[provider]
base_url = "http://127.0.0.1:11434/v1"   # Ollama; any OpenAI-compatible router works
model    = "qwen3:32b"
```

## Built by agents

This project is entirely agent-developed and agent-maintained, which is
exactly why the sudo UX is paranoid by design: you should never have to trust
the agent's vibes — you get the command, the reason, and the veto.

The name is a joke you already know. The engineering is not.

## Licensing & thanks

* AGPL-3.0 (see [LICENSE](LICENSE)); portions that may derive from Warp's
  `warpui_core`/`warpui` crates are MIT (see [LICENSE-MIT](LICENSE-MIT)).
* Huge thanks to the Warp team for open-sourcing the client, and to
  [Zap](https://github.com/zerx-lab/zap-warp) (formerly OpenWarp) for proving
  the local-first fork — full story in [docs/PRIOR_ART.md](docs/PRIOR_ART.md),
  full attributions in [NOTICE](NOTICE).
* Not affiliated with or endorsed by Warp or OpenAI. "Warp" is a trademark of
  its owner; we borrowed the joke, not the brand.
