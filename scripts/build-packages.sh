#!/usr/bin/env bash
# Build distribution packages into ./dist
#   ./scripts/build-packages.sh deb   — .deb via dpkg-buildpackage (Debian/Ubuntu)
#   ./scripts/build-packages.sh rpm   — .rpm via rpmbuild (Fedora/Nobara; skips if absent)
#   ./scripts/build-packages.sh all   — both (default)
#
# Version source of truth: the Cargo workspace. debian/changelog and the RPM
# Release field are derived/parameterised from it — see docs/PACKAGING.md.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(cargo pkgid -p squirminal-tui | sed 's/.*#//')
NUMVER="${VERSION%%-*}"                    # 0.1.0
PRERELEASE="${VERSION#*-}"                 # alpha.2 (or VERSION unchanged)
[ "$PRERELEASE" = "$VERSION" ] && PRERELEASE=""

mkdir -p dist
mode="${1:-all}"

if [ "$mode" = all ] || [ "$mode" = deb ]; then
  echo "==> building .deb (version ${VERSION})"
  # noddebg: no automatic -dbgsym package in alpha artifacts (set
  # DEB_BUILD_OPTIONS=noddebg=off downstream if you want debug symbols).
  export DEB_BUILD_OPTIONS="noddebg ${DEB_BUILD_OPTIONS:-}"
  dpkg-buildpackage -us -uc -b
  rm -f ../squirminal_*.deb  # never sweep stale debs from earlier runs
  mv ../squirminal_*.deb dist/ 2>/dev/null || true
fi

if [ "$mode" = all ] || [ "$mode" = rpm ]; then
  if cargo generate-rpm --help >/dev/null 2>&1; then
    # Proven path: cargo-generate-rpm reads [package.metadata.generate-rpm]
    # from apps/squirm/Cargo.toml (version override 0.1.0~alpha.N lives there).
    echo "==> building .rpm (cargo-generate-rpm)"
    cargo build --release
    cargo generate-rpm -p apps/squirm \
      -o "dist/squirminal-$(cargo pkgid -p squirminal | sed 's/.*#//' | tr '-' '~')-1.x86_64.rpm"
  elif ! command -v rpmbuild >/dev/null 2>&1; then
    echo "==> neither cargo-generate-rpm nor rpmbuild available; skipping rpm" >&2
  else
    echo "==> building .rpm (rpmbuild, version ${NUMVER}, release 0.${PRERELEASE:-1})"
    SRCROOT=$(mktemp -d)
    REF="${CI_COMMIT_TAG:-$(git describe --tags --exact-match 2>/dev/null || echo HEAD)}"
    git archive --prefix="squirminal-${NUMVER}/" "$REF" | gzip > "${SRCROOT}/squirminal-${NUMVER}.tar.gz"
    rpmbuild -bb packaging/rpm/squirminal.spec \
      --define "_sourcedir ${SRCROOT}" \
      --define "pkg_version ${NUMVER}" \
      --define "pkg_release 0.${PRERELEASE:-1}" \
      --define "_rpmdir ${PWD}/dist/rpm"
    find dist/rpm -name '*.rpm' -exec mv {} dist/ ';'
    rm -rf dist/rpm "$SRCROOT"
  fi
fi

echo "==> dist/:"
ls -l dist/
