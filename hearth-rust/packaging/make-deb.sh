#!/usr/bin/env bash
# Packs the Rust Hearth Engine's programs (built with `cargo build --release`) into an installable .deb.
#   packaging/make-deb.sh VERSION OUT.deb
# VERSION is the owner's number (never picked here). Installs into /opt/hearth-engine-rust with commands in /usr/bin:
#   hearth-engine-rust          plays a level on its own (hearth-launcher)
#   hearth-engine-rust-editor   the editor
#   hearth-engine-rust-assets   the asset processor
# and the other tools under their own names. The "-rust" names sit beside the C++ engine's hearth-engine commands
# until the owner moves Noclip Protocol over; then the names switch (his call).
set -euo pipefail
version="${1:?give the version number (the owner picks it)}"
out="${2:?where the .deb goes}"
here="$(cd "$(dirname "$0")/.." && pwd)"
bin="$here/target/release"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/DEBIAN" "$root/opt/hearth-engine-rust/bin" "$root/usr/bin" "$root/usr/share/applications"
tools=(hearth-editor hearth-launcher hearth-processor hearth-pack hearth-script hearth-detail hearth-import hearth-levelgen hearth-logs hearth-link hearth-playtest hearth-project hearth-helper hearth-serialize)
for t in "${tools[@]}"; do
    if [ ! -x "$bin/$t" ]; then
        echo "$t wasn't built ($bin/$t); build with cargo build --release first" >&2
        exit 1
    fi
    install -m 0755 "$bin/$t" "$root/opt/hearth-engine-rust/bin/$t"
done
link() { ln -s "/opt/hearth-engine-rust/bin/$1" "$root/usr/bin/$2"; }
link hearth-launcher hearth-engine-rust
link hearth-editor hearth-engine-rust-editor
link hearth-processor hearth-engine-rust-assets
for t in hearth-pack hearth-script hearth-detail hearth-import hearth-levelgen hearth-serialize; do link "$t" "$t"; done
cat > "$root/usr/share/applications/hearth-engine-rust-editor.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Hearth Engine (Rust)
Comment=Make games: the Rust Hearth Engine's editor
Exec=hearth-engine-rust-editor
Terminal=false
Categories=Development;Game;
DESKTOP
size=$(du -sk "$root" | cut -f1)
cat > "$root/DEBIAN/control" <<CONTROL
Package: hearth-engine-rust
Version: $version
Architecture: amd64
Maintainer: Dragongamer9 <Dragongamer9@users.noreply.github.com>
Installed-Size: $size
Depends: libc6, libasound2t64 | libasound2, libudev1, libvulkan1, libxkbcommon0, libwayland-client0
Section: devel
Priority: optional
Homepage: https://hearthos.fun
Description: Hearth Engine, rewritten in Rust
 The editor, the game launcher, the asset processor and the engine's tools.
 Crash reports go to ~/.local/state/hearth-engine/crashes.
CONTROL
dpkg-deb --root-owner-group --build "$root" "$out" >/dev/null
echo "$out"
