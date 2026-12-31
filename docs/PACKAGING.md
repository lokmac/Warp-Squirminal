# Packaging

> **Status: in progress.** Packages are built as CI artifacts for
> development only and are **not published to releases yet**. Until this
> banner is removed, install from source — see the README's
> "Getting Squirminal" guide.

Version source of truth is the Cargo workspace (`Cargo.toml` →
`[workspace.package] version`). Everything else derives from it or is
parameterised at build time:

| Artifact | Source | Version handling |
|---|---|---|
| `.deb` | `debian/` (debhelper) | `debian/changelog` — bump alongside Cargo (use `~alpha.N`, dpkg forbids a second `-`) |
| `.rpm` | `packaging/rpm/squirminal.spec` | passed via `--define pkg_version/pkg_release` from `scripts/build-packages.sh` |
| Flatpak | `packaging/flathub/io.github.lokmac.Squirminal.json` | git tag pinned in the manifest |
| Snap | `packaging/snap/snapcraft.yaml` | `version:` field — bump alongside Cargo |
| Homebrew | `packaging/homebrew/squirminal.rb` | tag URL + `sha256` (compute: `curl -sL <tarball-url> \| sha256sum`) |

## Building locally

```sh
./scripts/build-packages.sh deb    # Debian/Ubuntu hosts
./scripts/build-packages.sh rpm    # Fedora/Nobara hosts (needs rpm-build)
```

CI builds deb+rpm as development artifacts on every push (deb on an Ubuntu
runner, rpm inside a Fedora container). They are attached to alpha
pre-releases only when present; releases never block on packaging.

## Flatpak & Snap (prepared, not published)

* Flatpak: `packaging/flathub/io.github.lokmac.Squirminal.json` —
  freedesktop 24.08 runtime + rust-stable SDK extension. Local build:
  `flatpak-builder --allow=network builddir packaging/flathub/io.github.lokmac.Squirminal.json`.
  Flathub submission additionally requires vendored cargo sources
  (flatpak-cargo-generator) — tracked in the roadmap.
* Snap: `packaging/snap/snapcraft.yaml` — core24, `classic` confinement.
  Local build: `snapcraft pack` from the repo root.

**Why the wide permissions:** a terminal emulator that cannot see the host
filesystem or spawn host shells is decoration. Both packages therefore ship
with deliberately broad access (`filesystem=host` / classic confinement),
the same posture as other packaged terminals — stated here so nobody has to
discover it via a permission prompt. The TUI (`squirminal-tui`) is deliberately
not sandboxed at all: it belongs in your real terminal, installed natively.

## Notes

* The build fetches crates from crates.io. For official distro archives
  (Debian main, Fedora repos) vendor them first (`cargo vendor`) — not
  needed for our own releases.
* `squirminal` (GUI entrypoint) is currently a scaffold; both it and
  `squirminal-tui` ship in one package so the TUI works from a single install.

## Homebrew tap (when ready)

1. Create a public repo `homebrew-squirminal` (e.g. under `lokmac/`).
2. Put the formula at `Formula/squirminal.rb` (copy
   `packaging/homebrew/squirminal.rb`, set the tag URL + sha256).
3. Users then run:
   ```sh
   brew tap <user>/squirminal https://github.com/<user>/homebrew-squirminal
   brew install squirminal
   ```
