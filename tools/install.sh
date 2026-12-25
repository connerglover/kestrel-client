#!/bin/sh
# Install Kestrel for this user, or take it away again with --remove.
# Profiles, worlds and settings stay in ~/.local/share/Kestrel either way.
set -eu
data=${XDG_DATA_HOME:-$HOME/.local/share}
to=$HOME/.local/opt/kestrel
entry=$data/applications/kestrel.desktop
icon=$data/icons/hicolor/scalable/apps/kestrel.svg
ours="kestrel-launcher addon licenses install.sh kestrel.svg before next update.json"

if [ "${1:-}" = --remove ]; then
    for name in $ours; do rm -rf "${to:?}/$name"; done
    rmdir "$to" 2>/dev/null || true
    rm -f "$entry" "$icon"
    echo "Kestrel is gone. Your profiles, worlds and settings are still in $data/Kestrel."
    exit
fi
from=$(cd "$(dirname "$0")" && pwd)
if [ "$from" != "$to" ]; then
    mkdir -p "$to"
    for name in $ours; do rm -rf "${to:?}/$name"; done
    cp -R "$from/kestrel-launcher" "$from/addon" "$from/licenses" "$from/install.sh" "$from/kestrel.svg" "$to/"
fi
chmod +x "$to/kestrel-launcher" "$to/install.sh"
mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
cp "$to/kestrel.svg" "$icon"
cat > "$entry" <<END
[Desktop Entry]
Type=Application
Name=Kestrel
Comment=Play Minecraft 1.8.9
Exec="$to/kestrel-launcher"
Icon=kestrel
Terminal=false
Categories=Game;
END
echo "Kestrel is in your applications. To remove it, run $to/install.sh --remove"
