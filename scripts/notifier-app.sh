#!/usr/bin/env bash
set -euo pipefail

readonly PROGRAM=${1:?Give the program, the folder for the app, and release or development.}
readonly FOLDER=${2:?Give the folder for the app.}
readonly APP="$FOLDER/tako Notifier.app"
readonly BUILT_FOR=${3:?Say release or development.}
REPO=$(cd "$(dirname "$0")/.." && pwd -P)
readonly REPO
readonly LOGO="$REPO/assets/logo/png"
readonly DEVELOPMENT_ID=io.github.andresousadotpt.tako.notifier.development
readonly DEVELOPMENT_NAME="tako (development)"

mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$PROGRAM" "$APP/Contents/MacOS/tako-notifier"
cp "$REPO/crates/notifier/bundle/Info.plist" "$APP/Contents/Info.plist"

change() {
    /usr/bin/plutil -replace "$1" -string "$2" "$APP/Contents/Info.plist"
}

if [ "$BUILT_FOR" = development ]; then
    change CFBundleIdentifier "$DEVELOPMENT_ID"
    change CFBundleName "$DEVELOPMENT_NAME"
    change CFBundleDisplayName "$DEVELOPMENT_NAME"
fi

icons=$(mktemp -d "$FOLDER/icons.XXXXXX")
trap 'rm -rf "$icons"' EXIT
mkdir "$icons/tako.iconset"
for size in 16 32 128 256 512; do
    cp "$LOGO/tako-$size.png" "$icons/tako.iconset/icon_${size}x$size.png"
    cp "$LOGO/tako-$((size * 2)).png" "$icons/tako.iconset/icon_${size}x$size@2x.png"
done
/usr/bin/iconutil --convert icns --output "$APP/Contents/Resources/tako.icns" "$icons/tako.iconset"
