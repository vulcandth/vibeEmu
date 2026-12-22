#!/usr/bin/env bash
# Reuse the portable tree. Build on the same architecture as the package.
set -euo pipefail

target=${1:?Pass a Linux Rust target}
arch=$(dpkg --print-architecture)
case "$target:$arch" in
    x86_64-unknown-linux-gnu:amd64|aarch64-unknown-linux-gnu:arm64) ;;
    *) echo "Cannot determine dependencies for $target on $arch" >&2; exit 1 ;;
esac

portable="dist/linux/$target"
work=$(mktemp -d)
package="$work/vibeemu"
doc="$package/usr/share/doc/vibeemu"
install -Dm755 "$portable/vibeEmu" "$package/usr/bin/vibeEmu"
install -Dm644 "$portable/LICENSE" "$doc/copyright"
install -Dm644 "$portable/THIRD_PARTY_LICENSES.md" "$doc/THIRD_PARTY_LICENSES.md"
cp -R "$portable/share/." "$package/usr/share/"

# dpkg-shlibdeps uses the native package database to find the minimum ABI
# versions. Library names (including t64 transitions) vary across releases.
mkdir -p "$work/debian" "$package/DEBIAN"
cat > "$work/debian/control" <<'EOF'
Source: vibeemu

Package: vibeemu
Architecture: any
EOF
deps=$(cd "$work" && dpkg-shlibdeps -O -e"$package/usr/bin/vibeEmu" | sed -n 's/^shlibs:Depends=//p')
test -n "$deps"
cat > "$package/DEBIAN/control" <<EOF
Package: vibeemu
Version: ${VIBEEMU_DEB_VERSION:?Set a Debian package version}
Section: games
Priority: optional
Architecture: $arch
Maintainer: ${VIBEEMU_DEB_MAINTAINER:?Set the package maintainer}
Depends: $deps
Installed-Size: $(du -ks "$package/usr" | cut -f1)
Homepage: https://vulcandth.github.io/vibeEmu/
Description: Game Boy and Game Boy Color emulator and debugger
 Play and debug games with a disassembler, tile viewer and profiler.
EOF

dpkg-deb --build --root-owner-group "$package" "dist/vibeEmu-linux-$target.deb"
