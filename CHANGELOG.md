# Changelog

All notable changes. Versions follow docs/VERSIONING.md (pre-release alphas).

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
