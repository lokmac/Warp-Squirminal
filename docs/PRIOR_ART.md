# Prior art & acknowledgements

Warp Squirminal stands on the shoulders of two projects in particular.

## Warp

[Warp](https://github.com/warpdotdev/Warp) (AGPL-3.0) is the terminal whose
concept this project follows: block-based output, AI woven into the shell
session, a first-class agent loop. Warp Squirminal is an independent,
local-first implementation of that concept; it is not affiliated with,
sponsored by, or endorsed by Warp or its maintainers. As of the v0.1 line no
code has been ported from upstream Warp; when code derived from Warp's
AGPL/MIT components lands, it will be marked in `NOTICE` and the relevant
`LICENSE-*` files.

## Zap (formerly OpenWarp)

[Zap](https://github.com/zerx-lab/zap-warp) (AGPL-3.0) is the leading
open, local-first fork of Warp: it strips the mandatory cloud layer and adds
bring-your-own-provider support across OpenAI-compatible and native
protocols. It proved the hardest part of this design space is viable, and it
sharpened several choices here:

* **Keyring-backed provider secrets** — API keys belong in the OS credential
  store (Keychain / libsecret / DPAPI), keyed per provider, never in a
  plaintext config file.
* **Forgiving base-URL normalisation** — users paste `host:port`, `host/v1`,
  `host/openai/v1`…; the client normalises rather than rejects.
* **Per-model-family prompt templates** — small local models frequently
  hallucinate tool names; pinning the exact tool name and defining a JSON
  fallback for APIs without native tool-calling makes agents usable on
  local inference.

Zap remains a GUI terminal; Warp Squirminal's distinct goals are the
full-page TUI twin (`!` command / `/` agent modes), post-quantum-secured
transport, transparent privilege-escalation UX, and a distro packaging and
support policy (see `docs/SUPPORT_POLICY.md`). Zap's own upstream-tracking
status also informs this project's decision to keep the core small and
independently maintainable.

**Status & decision (2026-12-29).** Zap's repository was archived by its
owner on 2026-11-17 (read-only; last code 2026-09-27). Adopting Zap's
codebase as our GUI source was explicitly considered and **declined**: this
project stays a clean, independently maintainable rebuild, mining Zap and
its successors for ideas only. The active continuation of Zap's lineage is
[q0wkp/zap-ng](https://github.com/q0wkp/zap-ng) (AGPL-3.0), which is watched
for ideas and security-relevant fixes like any other prior art — notably its
"keep deviations separate so upstream fixes keep flowing" discipline, which
this project's docs/UX.md parity matrix follows in spirit.

## Everyone else

The Rust ecosystem crates listed in `Cargo.lock`, the maintainers of the
OpenAI-compatible inference engines this tool targets (Ollama, vLLM,
llama.cpp, LM Studio, LiteLLM and similar), and the Linux distro packagers
whose conventions `docs/PACKAGING.md` follows. Thank you.
