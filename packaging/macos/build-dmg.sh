#!/usr/bin/env bash
# Create a drag-to-Applications disk image from the verified universal app.
set -euo pipefail

image=dist/macos/vibeEmu.dmg
work=$(mktemp -d)
mkdir "$work/content" "$work/mounted"
ditto vibeEmu.app "$work/content/vibeEmu.app"
ln -s /Applications "$work/content/Applications"
hdiutil create -volname vibeEmu -srcfolder "$work/content" -format UDZO -fs HFS+ -ov "$image"
hdiutil verify "$image"
hdiutil attach "$image" -nobrowse -readonly -noautoopen -mountpoint "$work/mounted"
trap 'hdiutil detach "$work/mounted"' EXIT
test "$(readlink "$work/mounted/Applications")" = /Applications
app="$work/mounted/vibeEmu.app"
codesign --verify --strict "$app"
cmp "$app/Contents/MacOS/vibeEmu" vibeEmu.app/Contents/MacOS/vibeEmu
test "$("$app/Contents/MacOS/vibeEmu" --version)" = "vibeEmu $VIBEEMU_APP_VERSION"
