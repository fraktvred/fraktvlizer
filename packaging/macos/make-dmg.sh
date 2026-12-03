#!/bin/sh
# Makes Fraktvlizer.app from a release's files and puts it into a drag-to-Applications DMG.
#
#   make-dmg.sh <files> <version> <out.dmg>
#
# <files> holds what the release workflow packs: fraktvlizer, ffmpeg, LICENSE, FFMPEG.txt and,
# when built, Syphon.framework and SYPHON-LICENSE.txt. The app finds ffmpeg beside its binary
# (engine `program`) and Syphon in ../Frameworks (output `send/syphon.rs`), so the bundle puts
# them there.
#
# SIGN_IDENTITY names the code-signing certificate (its common name or SHA-1) in the keychains on
# the search list; without it everything is signed ad hoc. The project's own certificate is
# self-made, so Gatekeeper still asks once at the first open, but macOS keeps the camera and audio
# permissions across updates, which it does not for an ad-hoc signed app. No hardened runtime:
# without a Team ID its library check would refuse Syphon, and it only matters for notarisation.
# DMGBUILD is the dmgbuild program to run (default: dmgbuild on the PATH).
set -eu

files=$1
version=$2
out=$3
identity=${SIGN_IDENTITY:--}
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

app="$work/Fraktvlizer.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$files/fraktvlizer" "$files/ffmpeg" "$app/Contents/MacOS/"
# only code goes into MacOS and Frameworks, or codesign takes the texts for code
for text in LICENSE FFMPEG.txt SYPHON-LICENSE.txt; do
  [ -f "$files/$text" ] && cp "$files/$text" "$app/Contents/Resources/"
done
if [ -d "$files/Syphon.framework" ]; then
  mkdir -p "$app/Contents/Frameworks"
  cp -R "$files/Syphon.framework" "$app/Contents/Frameworks/"
fi
sed "s/VERSION/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" > /dev/null

# the Dock icon from the 512 px picture in Apple's template; iconutil wants every size
iconset="$work/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size "$repo/crates/ui/icon-macos.png" --out "$iconset/icon_${size}x${size}.png" > /dev/null
  [ $size -le 256 ] && sips -z $((size * 2)) $((size * 2)) "$repo/crates/ui/icon-macos.png" \
    --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"

# inside out: each piece before what holds it (never --deep, which signs nested code its own way)
codesign --force --timestamp=none --sign "$identity" "$app/Contents/MacOS/ffmpeg"
[ -d "$app/Contents/Frameworks/Syphon.framework" ] &&
  codesign --force --timestamp=none --sign "$identity" "$app/Contents/Frameworks/Syphon.framework"
codesign --force --timestamp=none --sign "$identity" --identifier com.fraktvred.fraktvlizer "$app"
codesign --verify --strict --verbose=1 "$app"

rm -f "$out"
"${DMGBUILD:-dmgbuild}" -s "$here/dmg-settings.py" -D app="$app" -D icon="$app/Contents/Resources/AppIcon.icns" \
  -D background="$here/background.tiff" Fraktvlizer "$out"
# The DMG itself stays unsigned: Gatekeeper refuses to open a downloaded image signed by a
# certificate it does not trust, while an unsigned one mounts and leaves the question to the app.
