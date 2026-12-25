#!/bin/bash
# Open the disk image, look at its window, and start the app for a moment.
set -euo pipefail
mkdir -p out/tried
image=$(ls out/pack/*.dmg)
place=$(hdiutil attach -nobrowse "$image" | sed -n 's/.*\(\/Volumes\/.*\)/\1/p' | tail -1)
app="$place/Kestrel.app"
# A picture is nice to have, but the computer may not allow it.
open "$place"; sleep 6
screencapture -x out/tried/image.png || true
codesign --verify --strict --verbose=2 "$app"
if [ -n "${KESTREL_NOTARY_KEY:-}" ]; then
  xcrun stapler validate "$image"; xcrun stapler validate "$app"
  spctl --assess --type execute --verbose=2 "$app"
fi
lipo -info "$app/Contents/MacOS/kestrel-launcher" "$app/Contents/Resources/addon/libkestrel_bridge.dylib"
[ -L "$place/Applications" ]
copy=$(mktemp -d)/Kestrel.app; ditto "$app" "$copy"
HOME=$(mktemp -d) "$copy/Contents/MacOS/kestrel-launcher" & started=$!
sleep 20
screencapture -x out/tried/app.png || true
kill -0 $started
kill $started
hdiutil detach "$place" -force
echo "The image opened, and the app stayed open."
