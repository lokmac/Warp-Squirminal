# Fleet spike (experimental)

Spike for the fleet architecture: per-device agents (`squirmd`) orchestrated
from a central container (`squirm-hub`) with a web console and phone PWA.
Design + open questions: [`../../docs/FLEET.md`](../../docs/FLEET.md).

**This workspace is deliberately isolated.** It is *not* a member of the main
cargo workspace, nothing on the main path depends on it, and `cargo build` at
the repo root never compiles it. If the design is never adopted, deleting
`experiments/fleet/` and `docs/FLEET.md` removes the entire experiment.

Build and test:

```sh
cd experiments/fleet
cargo test
```

Crates:

* `fleet-proto` — the wire protocol (versioned JSON envelopes). Real types,
  round-trip tested. Mirrors `squirm-policy::ElevationRequest` field-for-field
  so graduation is a type alias, not a migration.
* `fleet-hub` — orchestrator stub. Compiles; relay/registry/auth are TODO.
* `fleet-agent` — `squirmd` device-agent stub. Compiles; the real one wraps
  `squirm-agent` + `squirm-policy`.

`web/index.html` is a static console mock for layout review — no framework
is chosen until the layout is agreed. `hub/` holds the container recipe and
a compose file that binds loopback by default (see the security notes in
`docs/FLEET.md`; remote use means an overlay address, never a public one).
