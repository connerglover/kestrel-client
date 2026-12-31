#!/bin/bash
# Open the disk image, look at its window, and start the app for a moment.
set -euo pipefail
mkdir -p out/tried
image=$(ls out/pack/*.dmg)
place=$(hdiutil attach -nobrowse "$image" | sed -n 's/.*\(\/Volumes\/.*\)/\1/p' | tail -1)
app="$place/Sparrow.app"
# A picture is nice to have, but the computer may not allow it.
open "$place"; sleep 6
screencapture -x out/tried/image.png || true
codesign --verify --strict --verbose=2 "$app"
if codesign -dvv "$app" 2>&1 | grep -q "^Authority=Developer ID"; then
  xcrun stapler validate "$image"
  spctl --assess --type execute --verbose=2 "$app"
fi
lipo -info "$app/Contents/MacOS/kestrel-launcher" "$app/Contents/Resources/addon/libkestrel_bridge.dylib"
[ -L "$place/Applications" ]
copy=$(mktemp -d)/Sparrow.app; ditto "$app" "$copy"
HOME=$(mktemp -d) "$copy/Contents/MacOS/kestrel-launcher" & started=$!
sleep 20
screencapture -x out/tried/app.png || true
kill -0 $started
# Clicks once got lost on a Mac, so it has to close by its own button.
swift "$(dirname "$0")/close.swift"
sleep 5
if kill -0 $started 2> /dev/null; then echo "::error::The app ignored a click on Close."; kill $started; exit 1; fi
hdiutil detach "$place" -force
echo "The image opened, and the app stayed open until a click closed it."
