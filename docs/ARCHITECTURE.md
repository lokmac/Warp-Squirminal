# Warp Squirminal — Architecture

Warp Squirminal is a local-first, agent-operated terminal in the spirit of
Warp (see `NOTICE` for attribution and licensing), rebuilt so that **all AI
flows go to a user-configured OpenAI-compatible endpoint** — Ollama, vLLM,
llama.cpp, LM Studio, LiteLLM, LocalAI, or any router on the LAN. There is no
vendor cloud, no account, no telemetry.

## Workspace layout

```
crates/
  squirm-config     TOML config: provider endpoint, model, UI prefs
  squirm-terminal   terminal core: PTY, VT emulation, block model, input modes
  squirm-ai         OpenAI-compatible client (chat completions, /models, SSE)
  squirm-agent      agent loop: conversation, tool calls, policy-gated execution
  squirm-policy     approval engine: the transparent sudo UX (see SUDO_UX.md)
  squirm-net        TLS policy: TLS 1.3, PQ hybrid key exchange, local-only rules
  squirm-dashboard  Dashboard state: sessions, per-model token ledger, action queue
apps/
  squirminal        GUI front-end (apps/squirm; binary: `squirminal`) — wgpu, Wayland + X11
  squirminal-tui    full-page TUI twin (binary: `squirminal-tui`) — ratatui
```

Both fronts share everything that matters: the terminal core, the agent loop,
the policy gate, and the keybinding contract (`!` command mode, `/` agent
mode, plain input = shell). The TUI is not a toy — it is the fallback and
scripting surface, and CI runs its mode logic through the same
`squirm-terminal` code the GUI uses.

## Data flow

```
keystrokes → front-end (GUI/TUI) → input mode (!, /, plain)
   plain  → PTY → shell → block capture
   !cmd   → policy gate → PTY (elevation → approval card) → block
   /agent → squirm-agent → squirm-ai → [user endpoint] → proposed actions
                                        → policy gate → human approval → PTY
```

## Key decisions

* **D1 — Rust everywhere.** Both fronts and all core logic are Rust. The GUI
  renderer is wgpu-based (Wayland and X11 backends; KDE and GNOME are first
  class, no compositor assumptions beyond the protocol).
* **D2 — Fork posture toward upstream Warp.** Upstream `warpdotdev/Warp`
  (AGPL-3.0) is a *reference implementation*; code may be selectively ported
  where that beats rewriting (VT tables, block model details). Nothing is
  ported as of v0.1. Anything ported stays AGPL and is noted in `NOTICE`. The
  MIT-licensed `warpui` crates may be used under MIT (tracked in
  `LICENSE-MIT`).
* **D3 — One endpoint, no fallbacks.** The AI client dials exactly the
  configured URL. If it's down, the error says so. No "helpful" fallback to a
  public API.
* **D4 — Plaintext only on loopback.** `http://` is accepted for
  `127.0.0.1`/`::1`/`localhost` only (the Ollama default). Anything beyond
  loopback must be `https://` with TLS 1.3.
* **D5 — Post-quantum transport.** Hybrid X25519+ML-KEM-768 (FIPS 203) key
  exchange via rustls + aws-lc-rs (`squirm-net`, always on). See SECURITY.md.
* **D6 — Elevation is a first-class UX object.** Every sudo/doas request is an
  `ElevationRequest` with a mandatory justification, rendered identically in
  GUI and TUI. See SUDO_UX.md.
* **D7 — Local-only for now.** Nothing listens on a socket. The future server
  mode (agentic hosting) will bind loopback by default and require explicit
  opt-in to expose, with PQ auth designed in from the start.

## Roadmap snapshot

See `docs/ROADMAP.md`. Version policy in `docs/VERSIONING.md`.
