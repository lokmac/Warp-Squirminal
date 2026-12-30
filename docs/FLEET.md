# Fleet Architecture (experimental — not committed)

**Status: SPIKE.** This document explores the server mode foreshadowed by
D7 (`ARCHITECTURE.md`): agents running on each device, orchestrated from a
central container, with a web console and a phone front-end. Nothing here is
adopted. The main product stays local-only until an explicit decision is made
to graduate this design (see *Graduation path*).

## What it is

Three new pieces around the existing local stack:

```
                    ┌────────────────────────────────────┐
                    │  squirm-hub  (container, LAN/VPN)  │
                    │  registry · relay · web console    │
                    │  approval inbox · audit log        │
                    └───────▲──────────▲──────────▲──────┘
                 WSS (PQ)   │          │          │
              ┌─────────────┘          │          └─────────────┐
              │                        │                        │
      ┌───────┴───────┐        ┌───────┴───────┐        ┌───────┴───────┐
      │  squirmd      │        │  squirmd      │        │  phone (PWA)  │
      │  desktop 1    │        │  laptop /     │        │  console +    │
      │  (squirm-     │        │  server N     │        │  approvals    │
      │   agent core) │        └───────────────┘        └───────────────┘
      └───────────────┘
```

* **`squirmd`** — the device agent. A headless wrapper around the *existing*
  `squirm-agent` loop, `squirm-terminal` block model and `squirm-policy`
  gate. It is the only component that can execute anything, and it runs on
  the device, under the device owner's account.
* **`squirm-hub`** — the orchestrator. One container: device registry,
  WebSocket relay, static web console, approval inbox, append-only audit
  log. It **relays intent; it never executes**.
* **Web console / PWA** — one responsive app served by the hub. Desktop
  browsers get the full console; phones install the same app to the
  home screen (live sessions, approval push, QR pairing). A native app is a
  later option, not a launch requirement.

## Design rules (inherited, not renegotiated)

1. **The device says the final yes.** Every mutating action carries a
   `RequestOrigin` and passes the device-side `squirm-policy` gate before it
   touches a PTY. The hub can *ask*; only the device (or an explicitly
   delegated allowlist) can *allow*. Hub compromise therefore cannot
   execute commands — it can at worst spam approval prompts and read
   whatever telemetry the device opts to stream.
2. **Devices dial out; the hub never dials in.** Agents open an outbound
   WSS connection to the hub and multiplex sessions over it. No inbound
   ports on devices, NAT-friendly, nothing to punch.
3. **Same transport policy as everything else.** `squirm-net`: rustls +
   aws-lc-rs, TLS 1.2–1.3 AEAD-only with hybrid X25519+ML-KEM-768 offered
   first. `http://` remains loopback-only — which in practice means the hub
   is reached over `https://` on a LAN/overlay address, or `http://` only
   when the hub runs on the same machine as its client.
4. **No public exposure.** The hub binds a LAN or overlay address
   (Tailscale/WireGuard) — never a public interface. No vendor cloud, no
   accounts, no telemetry; the hub *is* your server, on your hardware.
5. **Elevation UX is unchanged.** `ElevationRequest` with mandatory
   justification (D6) renders in the console and the PWA exactly as it does
   in GUI/TUI: same fields, same sanitisation, same deny-by-default.

## Components

### squirmd (device agent)

* Reuses `squirm-config` (TOML), `squirm-agent`, `squirm-terminal`,
  `squirm-policy`. No new execution engine.
* Owns a long-lived **ed25519 device key**; `device_id` is its
  fingerprint. Key lives in the OS keyring where available, else a 0600
  file (same policy as F-05 for API keys).
* Modes per device, set **on the device** (hub cannot change them):
  * `mirror` (default) — remote requests require approval; prompts appear
    locally *and* on the hub; first answer wins; timeout ⇒ deny.
  * `delegated` — requests matching a device-side allowlist
    (program + arg globs + cwd + max risk) run without a prompt; everything
    else falls back to `mirror`.
  * `headless` — for servers: `delegated` allowlist only; anything outside
    it is refused, not queued.
* Streams **blocks**, not raw PTY bytes: the same block objects the local
  UIs render, so the console shows structured command/output pairs.
  Streaming is opt-in per device and can be reduced to exit codes +
  durations.
* Runs as a user systemd service (Linux) / launchd agent (macOS). One
  `squirmd` per user, never as root.

### squirm-hub (orchestrator container)

* Single static binary + static console assets; container is `debian:
  slim`-runtime, non-root, state in one volume (`/var/lib/squirm-hub`:
  SQLite + hub signing key + audit log).
* SQLite tables: `devices`, `sessions`, `commands`, `approvals`, `audit`.
  Audit rows are hash-chained (`row_n.hash = H(row_n-1.hash ‖ row_n)`) so
  tampering is detectable; devices keep their own independent chain.
* AuthN:
  * **Devices:** register by one-time pairing code (short TTL, single use),
    then authenticate with their device key on every reconnect.
  * **Humans:** hub admin token (hashed at rest) + optional TOTP. Single
    operator model at first; multi-user is an open question, not a v1
    feature.
* Relay only holds session data in memory; persistence is commands,
  approvals and audit — not output — unless a device explicitly opts into
  hub-side output retention.

### Web console + phone PWA

* One app, served by the hub at its HTTPS origin. Vanilla TS or leptos —
  decision deferred; the spike ships a static mock (`experiments/fleet/
  web/`) so the layout can be judged before a framework is chosen.
* Views: device grid (online, load, last commands) · live session view
  (block stream, send command / agent prompt) · approval inbox (cards =
  `ElevationRequest` renderings) · audit search.
* Phone: installable PWA — manifest + service worker + WebSocket. QR
  pairing uses the camera (`BarcodeDetector`, fallback: paste the pairing
  URL). Web Push is unavailable outside a secure origin reachable by the
  browser — fine on the overlay, and the PWA polls the approval inbox while
  foregrounded. A native wrapper (Tauri v2) is only needed if background
  push over the overlay proves necessary.

## Protocol (`fleet-proto`)

Versioned JSON envelopes over WSS (`v: 1` per message; additive changes
only). Core types, defined for real in `experiments/fleet/crates/
fleet-proto`:

| direction | message | payload |
|---|---|---|
| device → hub | `Hello` | device key, hostname, agent version, mode |
| hub → device | `RegisterAck` | assigned `device_id`, session cap |
| device → hub | `Heartbeat` | uptime, load, active sessions |
| hub → device | `Command` | `RunShell { argv, cwd }` \| `AgentPrompt { text }` \| `Query` |
| device → hub | `CommandEvent` | `Started` / `Block(Block)` / `Exit { code }` |
| hub → device | `ApprovalDecision` | approve/deny + operator id + TTL check |
| device → hub | `ApprovalRequest` | the `ElevationRequest` verbatim |
| either | `Error` | machine code + human text |

`Command` carries `origin` (`Operator { who }` / `Agent { model }`) and a
hub-signed envelope; the device verifies the hub key and rejects stale
replays (nonce + monotonic counter).

## Deployment

`experiments/fleet/hub/` carries a `Containerfile` and `compose.yaml`.
Default bind is `127.0.0.1` (same-box hub); remote use means binding an
overlay address (`tailscale0`/`wg0`) — the compose file ships commented-out
and the README says why. Devices point at `https://hub.<your-tld>/` (or an
IP) in `~/.config/squirmd/config.toml` and are paired once with
`squirmd pair <one-time-code>`.

## What this does **not** change

* `cargo build` on `main` is untouched: the spike lives in
  `experiments/fleet/` as its **own cargo workspace** (its own
  `Cargo.lock`, its own `target/`), referenced by nothing in the main
  workspace. The main product keeps D7 ("nothing listens on a socket").
* No release, package, CI job or docs page on `main` mentions the fleet.
* `docs/ARCHITECTURE.md` on `main` is unchanged; the proposed decisions
  below exist only here, numbered as proposals.

## Proposed decisions (only if graduated)

* **D8 — Hub is a dumb relay.** Execution and policy live on devices; the
  hub holds registry, relay, UI, audit.
* **D9 — Outbound-only mesh.** Devices dial the hub over WSS; no device
  ever listens for hub connections.
* **D10 — Approval is device-side, mirrored to the hub.** First answer
  wins, timeout denies, delegation is an explicit device-side allowlist.
* **D11 — Blocks over bytes.** Remote views consume the block model, with
  per-device telemetry levels.
* **D12 — Phone = PWA first.** Native wrapper only if overlay push demands
  it.

## Open questions

* **Q-F1** — Is remote *control* actually wanted, or is monitoring +
  approvals enough? (Halves the attack surface if so.)
* **Q-F2** — Multi-operator ever (family/team), or strictly single-owner?
  Changes the auth model fundamentally.
* **Q-F3** — Hub-side output retention: never, opt-in per device, or
  encrypted-at-rest always?
* **Q-F4** — Does `squirmd` share the interactive session (attach to a
  running GUI/TUI session) or run its own detached sessions? v1 assumes
  detached; attach is a big UX win and a big complexity cost.
* **Q-F5** — Graduation target: separate binaries in this repo
  (`squirm-hub`, `squirmd`) vs. a sibling repo. Separate binaries in this
  repo is the current assumption.

## Effort & kill criteria

Rough, in focused build-sessions: protocol crate 1 · squirmd 4–6 · hub
relay + registry + auth 4–6 · console 4–6 · PWA polish 2 · packaging/CI 2.
≈ **3–4 weeks** of dedicated work to a genuinely usable v1; the spike
itself is hours.

Kill criteria — abandon the branch if: remote control turns out not to be
wanted (Q-F1 says "monitor only" — then a read-only telemetry agent is a
much smaller project); or the approval-latency UX on phones feels worse
than just SSHing in.

## Graduation path (if ever)

1. Move `experiments/fleet/crates/*` → `crates/fleet-*`, join the main
   workspace, wire `squirm-policy`/`squirm-net` types directly.
2. Adopt D8–D12 in `ARCHITECTURE.md`; add a ROADMAP milestone; extend
   SECURITY.md with the fleet threat model + a review pass.
3. Package the hub container separately from the terminal (never in the
   terminal's deb/rpm/flatpak).
4. Versioning: fleet components version with the app; hub refuses agents
   more than one minor apart.

## Where the spike lives

```
experiments/fleet/            own cargo workspace — main builds never see it
  crates/fleet-proto/         protocol types + round-trip tests (compiles)
  crates/fleet-hub/           hub stub (compiles; logic TODO)
  crates/fleet-agent/         squirmd stub (compiles; logic TODO)
  web/index.html              static console mock for layout review
  hub/Containerfile           hub container recipe
  hub/compose.yaml            127.0.0.1-only by default; overlay notes
```

Build the spike: `cd experiments/fleet && cargo test`.
