#!/usr/bin/env bash
# Builds a release binary and installs RustyEdit for the current user, with
# its icon and a launcher, so the app menu, the dock / taskbar and the
# window switcher show the RustyEdit icon. Run from anywhere:
#
#   ./scripts/install-linux.sh
#
# Installs into ~/.local (set PREFIX=/usr/local, as root, for everyone).
# To remove it, delete the files listed at the end.
set -euo pipefail
cd "$(dirname "$0")/.."

PREFIX="${PREFIX:-$HOME/.local}"

cargo build --release -p rustyedit

install -Dm755 target/release/rustyedit "$PREFIX/bin/rustyedit"
for dir in assets/linux/icons/hicolor/*/; do
    size=$(basename "$dir")
    install -Dm644 "$dir/apps/rustyedit.png" \
        "$PREFIX/share/icons/hicolor/$size/apps/rustyedit.png"
done
install -Dm644 assets/icon.svg "$PREFIX/share/icons/hicolor/scalable/apps/rustyedit.svg"
# The launcher runs the installed binary by its full path, so it works even
# when ~/.local/bin isn't on PATH.
sed "s|^Exec=rustyedit|Exec=$PREFIX/bin/rustyedit|" assets/linux/rustyedit.desktop \
    > /tmp/rustyedit.desktop
install -Dm644 /tmp/rustyedit.desktop "$PREFIX/share/applications/rustyedit.desktop"
rm -f /tmp/rustyedit.desktop

# Refresh the caches if the tools are there (they're optional).
command -v gtk-update-icon-cache >/dev/null &&
    gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true
command -v update-desktop-database >/dev/null &&
    update-desktop-database -q "$PREFIX/share/applications" || true

echo "Installed RustyEdit:"
echo "  $PREFIX/bin/rustyedit"
echo "  $PREFIX/share/applications/rustyedit.desktop"
echo "  $PREFIX/share/icons/hicolor/*/apps/rustyedit.{png,svg}"
