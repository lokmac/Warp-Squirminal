# Support Policy

Target platforms, from the latest current stable release onward:

| Platform | Baseline | Notes |
|---|---|---|
| Nobara Linux | latest stable (Fedora-based) | ships the Fedora RPM build |
| Fedora | latest stable | RPM, copr-style builds |
| Debian | latest stable (trixie / 13) | deb package; Debian-packaged Rust toolchain must meet MSRV |
| macOS | latest stable major onward | Apple Silicon + Intel; Homebrew formula |

Display stacks: **Wayland and X11 both first class**; KDE Plasma and GNOME
explicitly tested in CI-adjacent manual matrices. The TUI (`squirminal-tui`)
runs anywhere a PTY exists, including over SSH, and is the documented
fallback when a compositor misbehaves.

## Rolling support window

The project commits to a **10-year rolling support window**: any OS release
that is still supported by its distro/vendor is supported by Squirminal for
the remainder of that vendor window, subject to a minimum 10-year horizon
from the Squirminal version that first supported it. In practice:

* Build matrices keep every still-supported Fedora/Debian/Nobara/macOS
  release green.
* MSRV is chosen so the *oldest still-supported distro's packaged Rust* can
  build the workspace (currently targeted: rustc ≥ 1.80; revisit when the
  oldest supported distro ships newer).
* When a distro drops a release, Squirminal may drop it in the next MINOR
  bump, with a CHANGELOG note.

## Quantum posture

Support windows include crypto agility: if a transport primitive is broken
(e.g. a future attack on X25519), the PQ hybrid default (ML-KEM-768) is the
floor, and supported versions receive the update path. See SECURITY.md.
