#!/bin/sh
set -e
here=$(cd "$(dirname "$0")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}

install -Dm755 "$here/kiln" "$HOME/.local/bin/kiln"
install -Dm755 "$here/kiln-signin" "$HOME/.local/bin/kiln-signin"
install -Dm644 "$here/kiln.png" "$share/icons/hicolor/256x256/apps/kiln.png"
install -Dm644 "$here/kiln.desktop" "$share/applications/kiln.desktop"
sed -i "s|^Exec=kiln|Exec=$HOME/.local/bin/kiln|" "$share/applications/kiln.desktop"
echo "Kiln is in your app menu now."
