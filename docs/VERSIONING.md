# Versioning Policy

Warp Squirminal uses semver with an **alpha-only gate**:

* Format: `MAJOR.MINOR.PATCH-alpha.N` (e.g. `0.1.0-alpha.1`).
* Git tags: `v0.1.0-alpha.1`.
* The Cargo workspace version in the root `Cargo.toml` is the single source
  of truth; binaries print it via `env!("CARGO_PKG_VERSION")`.

## The gate

**Every release is a pre-release alpha.** `beta`, `rc`, and stable tags are
reserved for when the project is genuinely ready for them. No agent, CI job,
or contributor may tag or publish a `beta`, `rc`, or plain release — CI
enforces this and refuses any tag not matching `*-alpha.*`.

## Conventions

* `0.MINOR.PATCH-alpha.N` during the entire alpha era.
* `MINOR` bumps: user-visible features (new front-end capability, new tool).
* `PATCH` bumps: fixes only.
* `alpha.N` increments freely between tagged versions; every tagged alpha
  gets a CHANGELOG entry and a GitHub release marked pre-release.
