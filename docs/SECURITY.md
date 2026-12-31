# Security Policy

## Threat model (v0.x, local-only)

* The terminal runs locally; the PTY and shell are the user's own.
* Inference happens **over the network** to a user-configured
  OpenAI-compatible endpoint (LAN router or local engine). That link is the
  main external attack surface and the main harvest-now-decrypt-later target.
* There is no account system, no telemetry, no update pings, and nothing
  listening on any socket.

## Transport: post-quantum by default (release builds)

* rustls (aws-lc-rs) for all non-loopback endpoints (`squirm-net`): TLS
  1.2–1.3, AEAD-only suites, with the hybrid X25519+ML-KEM-768 key
  exchange offered first wherever the server supports TLS 1.3.
* **Hybrid X25519 + ML-KEM-768** key exchange (NIST FIPS 203) via
  rustls + aws-lc-rs — always on, not a build option. Hybrid means:
  quantum-secure *and* compatible with today's stacks; if ML-KEM is later
  broken, X25519 still protects the session.
* `http://` is refused for any non-loopback host (enforced in code, tested).
* API keys: never in argv, never in logs; OS keychain integration
  (Secret Service / macOS Keychain) is on the roadmap, `SQUIRM_API_KEY` env
  as the interim.

## Later server mode (agentic hosting) — design constraints now

* Bind loopback by default; explicit opt-in to expose; overlay/LAN assumed.
* Authentication will use post-quantum signatures (ML-DSA/FIPS 204) or
  PQ-hybrid TLS client auth; no bare tokens over plain TCP.
* Per-session policy gates: the elevation/approval model (SUDO_UX.md)
  carries over — a hosted Squirminal never runs elevated without a human
  approval event recorded per command.

## Crypto inventory

| Purpose | Primitive | Source |
|---|---|---|
| TLS key exchange | X25519 + ML-KEM-768 hybrid | rustls / aws-lc-rs (FIPS 203) |
| TLS AEAD | TLS 1.2–1.3 AEAD-only suites (AES-GCM / ChaCha20-Poly1305); PQ hybrid group on 1.3 | rustls |
| Root trust | webpki-roots (Mozilla bundle) | webpki-roots |
| Future auth sigs | ML-DSA-65 (planned) | aws-lc-rs / liboqs |

## Reporting

Open a GitHub issue for non-sensitive bugs; use a private advisory for
vulnerabilities. Include `squirminal --version` (alpha tags only at this stage).
