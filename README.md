# Warp Squirminal

> *"terminal squirminal"* — yes, on purpose.

An open-source, agent-developed terminal in the spirit of
[Warp](https://github.com/warpdotdev/Warp), rebuilt so **all AI runs against
your own OpenAI-compatible endpoint** — Ollama, vLLM, llama.cpp, LM Studio,
LiteLLM, LocalAI, or any router on your LAN. No account. No telemetry. No
vendor cloud. The terminal is local; inference is whatever you point it at.

**Status: `v0.1.0-alpha.2` — foundations.** All releases are pre-release
alphas. See [docs/VERSIONING.md](docs/VERSIONING.md).

## What's here today

* A Rust workspace: config, terminal core (block model + `!`//`/` input
  modes), OpenAI-compatible AI client, agent loop skeleton, and a policy
  engine that makes every `sudo` request **show you the readable command and
  a justification before anything runs** ([docs/SUDO_UX.md](docs/SUDO_UX.md)).
* `squirminal-tui` — a full-page terminal UI twin of the planned GUI, same
  shortcuts: plain input = shell, `!` = command mode, `/` = agent mode.
* `squirminal` — GUI entrypoint (wgpu block renderer lands in a later alpha).
* Post-quantum-ready transport: TLS 1.3 with hybrid **X25519 + ML-KEM-768**
  key exchange, plaintext refused beyond loopback
  ([docs/SECURITY.md](docs/SECURITY.md)).
* Support targets: Nobara, Fedora, Debian, macOS, with a 10-year rolling
  window tied to distro support ([docs/SUPPORT_POLICY.md](docs/SUPPORT_POLICY.md)).

## Getting Squirminal (build from source)

Alpha builds ship as source. The packaging pipeline (RPM/DEB/Homebrew) is
still maturing and publishes nothing yet — building from source is currently
the only supported install path.

### 1. Prerequisites

A Rust toolchain via [rustup](https://rustup.rs) — installs into your home
directory, no sudo:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

A C toolchain plus cmake (the crypto layer, aws-lc-rs, builds through cmake):

```sh
# Fedora / Nobara
sudo dnf install -y gcc make perl cmake
```

```sh
# Debian / Ubuntu
sudo apt install -y build-essential cmake perl
```

```sh
# macOS
xcode-select --install && brew install cmake
```

*Why sudo: these place compilers in system paths (`/usr/bin`). Nothing else
in this guide needs root.*

### 2. Download

```sh
git clone https://github.com/lokmac/Warp-Squirminal.git
cd Warp-Squirminal
```

Without git:

```sh
curl -L https://github.com/lokmac/Warp-Squirminal/archive/refs/tags/v0.1.0-alpha.2.tar.gz | tar xz
cd Warp-Squirminal-0.1.0-alpha.2
```

### 3. Build

```sh
cargo build --release --locked
```

First build takes a few minutes. Binaries land in `target/release/`:
`squirminal-tui` (the working full-page TUI) and `squirminal` (GUI entrypoint —
scaffold until the renderer lands).

### 4. Run

```sh
./target/release/squirminal-tui
```

Plain input is the shell line, `!` switches to command mode, `/` to agent
mode; Ctrl-C exits.

### 5. Put it on your PATH (optional, no sudo)

```sh
mkdir -p ~/.local/bin
cp target/release/squirminal target/release/squirminal-tui ~/.local/bin/
```

(`~/.local/bin` is on PATH by default in current Fedora/Nobara/Debian
sessions and most desktop environments.)

### 6. Point it at your inference endpoint

`~/.config/squirm/squirm.toml`:

```toml
[provider]
base_url = "http://127.0.0.1:11434/v1"   # Ollama; any OpenAI-compatible router works
model    = "qwen3:32b"
```

Plaintext `http://` is accepted for loopback only; anything beyond localhost
must be `https://` with post-quantum hybrid TLS
([docs/SECURITY.md](docs/SECURITY.md)).

### Verify, test, uninstall

```sh
cargo test --workspace     # from the source tree
```

```sh
rm ~/.local/bin/squirm*    # uninstall — nothing else was written
```

## Packages (in progress)

`.deb`, `.rpm`, Flatpak, Snap and a Homebrew formula are being wired up
([docs/PACKAGING.md](docs/PACKAGING.md)) but are **not published yet**.
Until they appear on the [releases
page](https://github.com/lokmac/Warp-Squirminal/releases), build from
source above.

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
