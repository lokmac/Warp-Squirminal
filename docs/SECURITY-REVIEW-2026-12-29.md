# Security review — 2026-12-29

Full review of the squirm codebase at `v0.1.0-alpha.2` (pre-GUI, pre-agent-loop).
Method: line-by-line read of every crate (`squirm-net`, `squirm-ai`,
`squirm-config`, `squirm-policy`, `squirm-terminal`, `squirm-agent`, TUI/GUI
apps), CI workflow audit, git-history secret sweep, dependency audit
(cargo-audit, 1695 advisories), and threat-model walk against the
local-first design in `docs/SECURITY.md`.

## Threat model recap

* The app runs on the user's machine; the only network egress is to **one
  user-configured OpenAI-compatible endpoint**.
* Secrets: optional endpoint API key. Trust boundary: the endpoint response
  (untrusted text), model-authored text (justifications, command
  suggestions), and — from v0.2 — the sudo execution path.
* No telemetry, no cloud fallback, no multi-tenant server surface yet.

## Findings

| ID | Severity | Area | Summary | Status |
|----|----------|------|---------|--------|
| F-01 | **High** | squirm-ai | `Client::new` never enforced the transport policy: a configured `http://remote` base URL would have shipped the bearer key in cleartext. The `scheme_allowed` guardrail existed but was not wired to the request path. | **Fixed** — `Client::new` now parses the URL and refuses any non-https (or unknown-scheme) endpoint to non-loopback hosts; 4 new tests. |
| F-02 | **High** | squirm-net | reqwest's default redirect policy follows up to 10 redirects **carrying the `Authorization` header** — a redirecting (or compromised) endpoint could exfiltrate the key to an arbitrary host. | **Fixed** — shared client now sets `redirect::Policy::none()` (OpenAI-compatible endpoints do not redirect). |
| F-03 | Medium | squirm-net | `is_loopback` matched any host starting `127.` — a DNS name like `127.evil.example` passes and would have been allowed over plaintext http. | **Fixed** — only IP literals (`127.0.0.0/8`, `::1`) and `localhost` count as loopback; tests added. |
| F-04 | Medium | squirm-config | `#[derive(Debug)]` on the provider config would print the API key through any `{:?}` logging path. | **Fixed** — hand-written `Debug` renders the key as `[set]`; test asserts the key never appears in output. |
| F-05 | Medium | squirm-config | `squirm.toml` may hold `api_key` in plaintext with no file-permission enforcement. | **Open → v0.2** — plan: OS keyring (`keyring` crate) with file fallback that enforces `0600` and warns. Interim mitigation: use `SQUIRM_API_KEY` env var (documented). |
| F-06 | Low-Med | squirm-policy | The sudo approval card interpolated justification/follow-up text verbatim; model-authored text containing ANSI escapes or newlines could forge card lines or spoof the terminal. | **Fixed** — all free-text fields sanitized (control chars → spaces) at render; test proves a forged line cannot appear. |
| F-07 | Low | squirm-ai | Endpoint error bodies were passed through unbounded into logs/UI. | **Fixed** — capped at 2 KiB with truncation marker. |
| F-08 | Low | docs | `docs/SECURITY.md` claimed "TLS 1.3 only"; rustls default provider actually negotiates TLS 1.2–1.3 (AEAD-only, PQ hybrid offered first). | **Fixed** — docs corrected to the accurate posture. |
| F-09 | Info | sudo path | No execution path exists yet (v0.2). Contract recorded in `docs/SECURITY.md`: execute via `execvp(argv)` — never a shell string; the display command is display-only; approval is per-request, justification mandatory. | Gate for v0.2 review. |
| F-10 | Info | CI supply chain | Actions referenced by mutable tag (`@v4`). | **Mitigated** — Dependabot `github-actions` ecosystem enabled; SHA-pinning is a v0.2 hardening task. |
| F-11 | Accepted | deps | 3 transitive advisories: `paste` (unmaintained), `lru` ×2 (unsoundnesses via ratatui 0.29's pinned 0.12). None is a known-exploitable vulnerability; affected APIs are not on paths we exercise. | **Accepted with time-box** — `audit.toml` ignores carry review dates (2027-03-31 / 2027-06-30); the daily scan re-flags expired reviews automatically. |

## Clean results

* **CI injection surface**: no `${{ }}` interpolations inside `run:` blocks;
  untrusted inputs never reach the shell.
* **History**: no credentials, keys, or `.env`/PEM files in any commit.
* **Release guard**: alpha-only tagging enforced in CI.
* **TUI**: ratatui renders through its buffer — endpoint/model text is not
  written raw to the terminal.
* **Terminal crate**: PTY setup uses `forkpty` + `execvp(shell, argv)`; no
  shell-string interpolation anywhere in the tree.

## Ongoing controls (live as of today)

1. **Daily security scan** (local cron, 13:15 ICT): `scripts/security-scan.sh`
   — cargo-audit vs `Cargo.lock`, credential sweep of tracked files, and
   expiry check of accepted-advisory review dates. New advisories fail the
   scan and are reported to this chat.
2. **Daily upstream sync** (local cron, 13:30 ICT):
   `scripts/upstream-sync.sh` — fast-forwards our `main`, digests new commits
   from `warpdotdev/Warp` and `zerx-lab/zap` (prior art), flags
   security-relevant upstream commits for deliberate porting. Nothing is
   auto-merged: upstream is AGPL and architecturally divergent; incorporation
   is a human/agent decision recorded in `docs/PRIOR_ART.md`.
3. **CI on every push/PR**: fmt, clippy `-D warnings`, tests, `cargo audit`,
   `cargo deny` (license policy), alpha-tag gate.
4. **Dependabot** (`.github/dependabot.yml`): weekly cargo + actions updates
   with fix PRs.

## Next review

v0.2 (sudo execution path + keyring) requires a review pass **before** the
elevation code ships — the policy crate's display layer is done; the moment
real `exec` lands, F-09's contract must be verified in code and tested.

---

## Addendum 2026-12-29 — independent scan triage (Mistral 4 Large, HEAD 877e086)

An independent scan by the owner produced findings H1/M1–M6/B1–B5. All are
in our own code (nothing ported from upstream Warp), so no upstream sync
concern applies. Triage:

| ID | Verdict | Action |
|----|---------|--------|
| H1 | **Valid** | Fixed pre-report (`1a943a1`): untracked debhelper state + binaries, gitignored. Blobs remain in history (~4 MB); rewrite deferred pre-1.0 by owner's call. |
| M1 | **Valid** | Fixed: `Client::from_config` applies the documented `SQUIRM_API_KEY` fallback; GUI app wired to it; test added. |
| M2 | **Valid** | Fixed: all actions SHA-pinned (Dependabot keeps pins fresh); workflow-level `permissions: contents: read`. |
| M3 | **Valid** | Fixed: `release` now `needs: [lint-test, supply-chain, packages]`, `packages` no longer `continue-on-error`, and the alpha-tag condition is on the publisher itself. |
| M4 | **Valid** | Fixed: 32 MiB hard cap on success-path bodies (chunked read), 300 s read timeout (generation-aware), 30 s timeout on the `/models` probe. |
| M5 | **Valid** | Fixed: dropped `org.freedesktop.secrets` talk-name (no keyring yet), pinned git source to a commit, removed non-standard `x-notes`. |
| M6 | **Valid** | Fixed: snap version `0.1.0-alpha3` (`~` rejected by snapcraft, LP #1777659). |
| B1 | **Partially rejected** | TLS 1.2 floor kept deliberately: rustls 1.2 is AEAD-only and keeps older self-hosted routers working; PQ hybrid applies on 1.3 regardless. Docs table aligned with prose. Owner may revisit. |
| B2 | **Valid** | Fixed: base URLs with userinfo/query/fragment rejected; request paths built with `Url::join`; tests. |
| B3 | **Valid** | Fixed: RAII `TerminalGuard` restores the terminal on error/panic; Ctrl/Alt combos no longer insert their base letter. |
| B4 | **Valid** | Fixed: sanitizer now strips Cf/invisible-format characters (bidi overrides, zero-width, BOM); test with U+202E. |
| B5 | **Valid** | Fixed: configurable `elevator` (sudo/doas) in display + card; neutral `local-model` default; stale-deb sweep in build script; `git describe` for source archives; `verify-rpm.py` usage guard; `fedora:43` pinned; `webpki-roots` aligned to 1.0. **Quinn finding is a false positive**: `Cargo.lock` lists the union of feature dependencies; `cargo tree -i quinn` is empty — it is not compiled. |
| Packaging tradeoffs | Acknowledged | Unchanged (documented; tap stays unpublished until sha + review). |
