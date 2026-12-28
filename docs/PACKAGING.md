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
| `.rpm` | `packaging/rpm/squirm.spec` | passed via `--define pkg_version/pkg_release` from `scripts/build-packages.sh` |
| Homebrew | `packaging/homebrew/squirm.rb` | tag URL + `sha256` (compute: `curl -sL <tarball-url> \| sha256sum`) |

## Building locally

```sh
./scripts/build-packages.sh deb    # Debian/Ubuntu hosts
./scripts/build-packages.sh rpm    # Fedora/Nobara hosts (needs rpm-build)
```

CI builds both on every push (deb on an Ubuntu runner, rpm inside a Fedora
container) and attaches them to alpha pre-releases on tag.

## Notes

* The build fetches crates from crates.io. For official distro archives
  (Debian main, Fedora repos) vendor them first (`cargo vendor`) — not
  needed for our own releases.
* `squirm` (GUI entrypoint) is currently a scaffold; both it and
  `squirm-tui` ship in one package so the TUI works from a single install.

## Homebrew tap (when ready)

1. Create a public repo `homebrew-squirm` (e.g. under `lokmac/`).
2. Put the formula at `Formula/squirm.rb` (copy
   `packaging/homebrew/squirm.rb`, set the tag URL + sha256).
3. Users then run:
   ```sh
   brew tap <user>/squirm https://github.com/<user>/homebrew-squirm
   brew install squirm
   ```
