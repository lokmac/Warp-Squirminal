# Changelog

All notable changes. Versions follow docs/VERSIONING.md (pre-release alphas).

## Unreleased (v0.2 line)

* **Dashboard** (`D`): watch page with a grid of agent sessions (state,
  tokens ↑/↓, context %, last command), live token totals per model, and
  an "actions required" feed. Sessions needing attention flash slowly;
  arrows select, Enter opens, `a`/`x` approve/deny, `n` new session.
  `sudo`/`doas` lines now queue as elevation cards instead of running —
  nothing elevated executes without an answer (docs/UX.md → Dashboard).
* New crate `squirm-dashboard` (UI-agnostic ledger + queue); agent turns
  now carry endpoint-reported token usage (`squirm-ai::Usage`), with an
  honest `~`-marked chars/4 fallback; per-session conversation history;
  `[provider] context_window` config for the ctx gauge.
* TUI core (docs/UX.md): real input editor (readline keys, word motions),
  persistent history with ↑/↓ and Ctrl+R fuzzy search, command blocks with
  captured execution (merged stdout+stderr, 512 KiB cap), agent chat against
  the configured endpoint, command palette (Ctrl+P), help overlay, status
  bar with endpoint probe.
* Shared "Squorping..." busy indicator while the agent generates
  (`squirm_terminal::squorping_with`).
* Binaries/packages renamed: `squirm` → `squirminal`, `squirm-tui` →
  `squirminal-tui` (deb, rpm, snap, brew, flatpak and the desktop entry
  follow). Library crates and the config namespace
  (`~/.config/squirm/squirm.toml`) are unchanged.

## v0.1.0-alpha.4 — 2026-12-29

Independent-scan remediation (triage table in docs/SECURITY-REVIEW-2026-12-29.md).

* Committed build artifacts removed from git (H1); debhelper state gitignored.
* `SQUIRM_API_KEY` environment fallback now actually wired into the client.
* Endpoint hardening: response size cap (32 MiB), read timeouts, base URLs
  with credentials/query/fragment rejected, request paths via `Url::join`.
* TUI: terminal restored on any error/panic (RAII guard); Ctrl/Alt combos no
  longer insert their base letter.
* Approval cards: bidi/zero-width characters stripped; elevator configurable
  (sudo/doas) and shown honestly on the card.
* CI: all actions SHA-pinned, least-privilege permissions, releases gated on
  packaging + supply-chain jobs and on the alpha tag itself; fedora:43 pinned.
* Packaging: snap version syntax fixed; flatpak drops keyring access and
  pins its source to a commit; Homebrew formula re-pinned for this tag.

## v0.1.0-alpha.3 — 2026-12-29

Security release — first full security review (docs/SECURITY-REVIEW-2026-12-29.md).

* squirm-ai: endpoint transport policy now enforced at client construction —
  plaintext `http://` to non-loopback hosts is refused before any request can
  carry an API key; endpoint error bodies capped at 2 KiB.
* squirm-net: HTTP redirects disabled on the shared client (reqwest carries
  `Authorization` across redirects — a key-exfiltration path); `is_loopback`
  now trusts IP literals only, not DNS names that merely look like 127/8.
* squirm-config: `Debug` output redacts the API key (`[set]`).
* squirm-policy: approval-card free-text fields sanitized — control
  characters (ANSI escapes, newlines) can no longer forge card lines.
* Supply chain: CI `supply-chain` job (cargo-audit + cargo-deny license
  policy), `audit.toml` with time-boxed triage, Dependabot (cargo + actions).
* Docs: TLS posture stated precisely (rustls 1.2–1.3, AEAD-only, hybrid
  X25519+ML-KEM-768 offered first). 7 new security regression tests.

## v0.1.0-alpha.2 — 2026-12-29

* Docs: full build-from-source guide (prerequisites → download → build →
  run → PATH → endpoint config → uninstall) is now the install path;
  packaging (`.deb`/`.rpm`/Flatpak/Snap/Homebrew) is in progress in CI and
  not yet published (docs/PACKAGING.md). Flatpak manifest
  (`io.github.lokmac.Squirminal`) and Snap recipe (core24, classic
  confinement) added with the terminal-vs-sandbox posture documented.
* CI: checkout/artifact actions v7 (repository uses the SHA-256 object
  format); macOS jobs best-effort under runner capacity issues; RPM job
  aligned with cargo-generate-rpm; alpha pre-releases publish source +
  notes, attaching packages only once the pipeline is green.
* Attributions corrected: no third-party sponsorship claims; nothing
  ported from upstream yet; prior art documented (docs/PRIOR_ART.md).

## v0.1.0-alpha.1 — 2026-12-28

First scaffold.

* Workspace: `squirm-config`, `squirm-terminal`, `squirm-ai`,
  `squirm-agent`, `squirm-policy`, `squirm-net`, `squirm-gui` (bin
  `squirm`), `squirm-tui` (bin `squirm-tui`).
* squirm-policy: `ElevationRequest` with mandatory justification, readable
  shell-quoted command rendering, approval card, audit-friendly structure,
  unit tests.
* squirm-ai: OpenAI-compatible client — `/models` probe and non-streaming
  chat completions; single-endpoint rule (no telemetry, no fallback).
* squirm-net: rustls TLS 1.3 policy on aws-lc-rs with hybrid
  X25519+ML-KEM-768 always on; plaintext restricted to loopback (tested).
* squirm-terminal: block model + input modes (`!` command, `/` agent),
  shared by both fronts (tested).
* squirm-tui: ratatui full-page skeleton with live mode classification.
* Licensing aligned with upstream Warp: AGPL-3.0 + MIT carve-out for warpui
  derivatives; NOTICE with attributions and non-affiliation disclaimer.
* Docs: ARCHITECTURE, VERSIONING (alpha gate), SUPPORT_POLICY (10-year
  rolling window), SECURITY (PQ posture), SUDO_UX, ROADMAP.
