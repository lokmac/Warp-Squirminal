# Roadmap (alpha era)

Everything here ships as `-alpha.N` pre-releases (docs/VERSIONING.md).

## v0.1.x — foundations (current)
- [x] Workspace scaffold, licensing (AGPL-3.0 + MIT warpui carve-out), docs
- [x] Config loading, OpenAI-compatible client (chat + /models probe)
- [x] Policy engine core (elevation requests, approval card, tests)
- [x] PQ-hybrid TLS transport (X25519+ML-KEM-768, always on), loopback-only
      plaintext rule
- [x] TUI skeleton (ratatui) with real input-mode classification
- [x] CI green on ubuntu / fedora / macOS matrices
- [x] Packaging: deb + rpm built in CI, attached to alpha pre-releases;
      Homebrew formula prepared (tap repo pending)

## v0.2.x — a real terminal
- [ ] PTY + VT emulation (portable-pty + vte), block capture model
- [ ] TUI: shell mode wired to PTY, blocks, scrollback, search
- [ ] `!` command mode end-to-end with policy gate
- [ ] Session log (audit trail for approvals)

## v0.3.x — the agent
- [ ] SSE streaming chat completions
- [ ] Tool-call loop (propose command → approval → execute → feed back)
- [ ] `/` agent mode in TUI, then GUI
- [ ] Keychain-backed API key storage

## v0.4.x — the GUI
- [ ] wgpu block renderer, Wayland + X11 (KDE/Gnome test matrix)
- [ ] Blocks: select, copy, search, rerun
- [ ] Approval dialogs from squirm-policy renderer

## v0.5.x+ — polish and the silliness budget
- [ ] Themes, keymap editor
- [ ] Squirm meter (a joke that must never affect behaviour — see README)
- [ ] Upstream Warp selective ports (VT tables, renderer ideas) under AGPL
- [ ] Server-mode design RFC (PQ auth, loopback default) before any code
