#!/usr/bin/env bash
# Install for this user without administrator privileges.
set -euo pipefail
cd "$(dirname "$0")"
if ! command -v cargo >/dev/null && [[ -f "$HOME/.cargo/env" ]]; then
    source "$HOME/.cargo/env"
fi
cargo build --locked --release
bin="$HOME/.local/bin/tintwake"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$data/applications/tintwake.desktop"
desktop="$(xdg-user-dir DESKTOP 2>/dev/null || printf '%s/Desktop' "$HOME")"
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/tintwake" "$bin"
install -Dm644 assets/tintwake.png "$data/icons/hicolor/256x256/apps/tintwake.png"
install -Dm644 assets/tintwake.svg "$data/icons/hicolor/scalable/apps/tintwake.svg"
install -Dm644 packaging/tintwake.xml "$data/mime/packages/tintwake.xml"
update-mime-database "$data/mime"
install -Dm644 packaging/tintwake.desktop "$app"
# A launcher started outside the login shell may have a minimal PATH.
desktop-file-edit --set-key=Exec --set-value="\"$bin\" %f" "$app"
desktop-file-validate "$app"
update-desktop-database "$data/applications"
if [[ "$desktop" != "$HOME" && -d "$desktop" ]]; then
    launcher="$desktop/Tintwake.desktop"
    install -m755 "$app" "$launcher"
    if ! gio set "$launcher" metadata::trusted true; then
        printf 'To activate the shortcut, right-click %s and select Allow Launching.\n' "$launcher"
    fi
    touch "$launcher"
    printf 'Desktop shortcut installed at %s\n' "$launcher"
fi
printf 'Installed %s\n' "$bin"
