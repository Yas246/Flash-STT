#!/bin/bash
# Construit « Flash STT.app » en release, le signe, le range dans
# build/Flash-STT-<version>-mac.zip (à essayer) et build/Flash-STT-<version>-Mac.dmg
# (à publier) puis efface le .app : aucune copie nue de
# l'app ne doit rester sur le disque (le Mac la montrerait en double).
#
#   ./bundle.sh                               signature ad hoc
#   FLASH_SIGN="Developer ID …" ./bundle.sh   signature avec cette identité
#   FLASH_BIN=/chemin/flash-stt ./bundle.sh   empaquette un binaire déjà construit
set -euo pipefail

cd "$(dirname "$0")"
root="$PWD"
export PATH="$HOME/.blood/bin:$PATH"

version="$(sed -n 's/^pub const VERSION: str = "\(.*\)"$/\1/p' core/types.blood)"
[ -n "$version" ] || { echo "version introuvable dans core/types.blood" >&2; exit 1; }

# Tout se monte hors du dépôt et disparaît à la sortie, même sur une erreur.
stage="$(mktemp -d "${TMPDIR:-/tmp}/flash-bundle.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
trap 'exit 130' INT TERM

app="$stage/Flash STT.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Helpers" "$contents/Resources/fonts" "$contents/Resources/icons"

bin="${FLASH_BIN:-}"
if [ -z "$bin" ]; then
    bin="$stage/flash-stt"
    blood build app --release -o "$bin"
fi
cp "$bin" "$contents/MacOS/flash-stt"
chmod 755 "$contents/MacOS/flash-stt"
strip -x "$contents/MacOS/flash-stt"

# Le programme qui fait réfléchir le modèle, livré dedans : rien à installer.
[ -x build/llama-server ] || ./llama.sh
cp build/llama-server "$contents/Helpers/llama-server"
cp build/llama.cpp-LICENSE "$contents/Resources/llama.cpp-LICENSE"

cp app/assets/fonts/* view/fonts/* "$contents/Resources/fonts/"
cp app/assets/icons/tray-*.png "$contents/Resources/icons/"
cp app/assets/icons/icon.icns "$contents/Resources/icon.icns"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Flash STT</string>
    <key>CFBundleDisplayName</key><string>Flash STT</string>
    <key>CFBundleIdentifier</key><string>com.flashstt.app</string>
    <key>CFBundleExecutable</key><string>flash-stt</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleIconFile</key><string>icon.icns</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
    <key>LSMinimumSystemVersion</key><string>15.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>Flash STT écoute ta voix pour l'écrire. L'audio reste sur ton Mac.</string>
</dict>
</plist>
PLIST
plutil -lint -s "$contents/Info.plist"

# Avec une vraie identité, Apple exige aussi l'horodatage et le mode durci.
hard=()
[ -z "${FLASH_SIGN:-}" ] || hard=(--options runtime --timestamp --entitlements app/flash.entitlements)
codesign --force --sign "${FLASH_SIGN:--}" ${hard[@]+"${hard[@]}"} --identifier com.flashstt.app.llama "$contents/Helpers/llama-server"
codesign --force --sign "${FLASH_SIGN:--}" ${hard[@]+"${hard[@]}"} --identifier com.flashstt.app "$app"
codesign --verify --strict "$app"

mkdir -p "$root/build"
zip="$root/build/Flash-STT-$version-mac.zip"
rm -f "$zip"
ditto -c -k --norsrc --keepParent "$app" "$zip"

# Le fichier que les gens téléchargent : l'app, à glisser dans Applications.
dmg="$root/build/Flash-STT-$version-Mac.dmg"
mkdir "$stage/dmg"
mv "$app" "$stage/dmg/"
ln -s /Applications "$stage/dmg/Applications"
hdiutil create -quiet -ov -volname "Flash STT" -srcfolder "$stage/dmg" -format UDZO "$dmg"
rm -rf "$stage/dmg"

echo "$zip"
echo "$dmg"
