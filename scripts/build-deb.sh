#!/usr/bin/env bash
# Builds dist/samo_VERSION_ARCH.deb for this kind of computer.   usage: scripts/build-deb.sh
#
# Needs Rust 1.92 or later and:
#   sudo apt install build-essential dpkg-dev libgtk-4-dev libadwaita-1-dev libpulse-dev
# The package works on this Ubuntu release and later ones, so build it on the oldest you want to support (24.04).
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p samo-linux -p samo-keys
version=$(cargo metadata --no-deps --format-version 1 | grep -o '"name":"samo-linux","version":"[^"]*"' | cut -d'"' -f8)
arch=$(dpkg --print-architecture)
id=io.github.olllayor.samo

work=target/deb
rm -rf "$work"
root=$work/root
install -Dm755 -s target/release/samo "$root/usr/bin/samo"
install -Dm755 -s target/release/samo-keys "$root/usr/lib/samo/samo-keys"
install -Dm644 linux/package/$id.desktop "$root/usr/share/applications/$id.desktop"
install -Dm644 linux/package/70-samo.rules "$root/usr/lib/udev/rules.d/70-samo.rules"
install -Dm644 LICENSE "$root/usr/share/doc/samo/copyright"
scripts/licenses.py "$(rustc -vV | sed -n 's/^host: //p')" samo-linux samo-keys > "$work/licenses"
install -Dm644 "$work/licenses" "$root/usr/share/doc/samo/libraries"
install -d "$root/usr/lib/modules-load.d" && echo uinput > "$root/usr/lib/modules-load.d/samo.conf"
for size in 16 32 128 256 512; do
  install -Dm644 mac/icon/samo.iconset/icon_${size}x$size.png "$root/usr/share/icons/hicolor/${size}x$size/apps/$id.png"
done

# dpkg-shlibdeps finds the libraries the programs need, and wants a source package around it
mkdir -p "$work/debian"
printf 'Source: samo\n\nPackage: samo\nArchitecture: any\n' > "$work/debian/control"
depends=$(cd "$work" && dpkg-shlibdeps -O root/usr/bin/samo root/usr/lib/samo/samo-keys | sed 's/^shlibs:Depends=//')

mkdir "$root/DEBIAN"
install -m755 linux/package/postinst "$root/DEBIAN/postinst"
cat > "$root/DEBIAN/control" <<END
Package: samo
Version: $version+$(git rev-list --count HEAD)
Architecture: $arch
Maintainer: olllayor <olllayor@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $depends, udev
Recommends: xwayland, pipewire-pulse | pulseaudio
Section: utils
Priority: optional
Homepage: https://github.com/olllayor/samo
Description: Voice dictation that runs on your computer
 Hold a key, speak, let go, and the text appears where your cursor is.
 The sound never leaves the computer.
END
mkdir -p dist
deb=dist/samo_${version}_$arch.deb
dpkg-deb --root-owner-group --build "$root" "$deb"
