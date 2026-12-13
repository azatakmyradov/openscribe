set -euo pipefail

stage=$(mktemp -d)
app="$stage/OpenScribe.app"
mkdir -p "$app/Contents/MacOS"
install -m 755 "$1" "$app/Contents/MacOS/openscribe"
plist="$app/Contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundleIdentifier -string com.github.azatakmyradov.openscribe "$plist"
plutil -insert CFBundleName -string OpenScribe "$plist"
plutil -insert CFBundleExecutable -string openscribe "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleShortVersionString -string "$VERSION" "$plist"
plutil -insert CFBundleVersion -string "$VERSION" "$plist"
plutil -insert NSHighResolutionCapable -bool true "$plist"
codesign --force --sign - "$app"
ln -s /Applications "$stage/Applications"
hdiutil create -volname OpenScribe -srcfolder "$stage" -format UDZO "$2"

mount=$(mktemp -d)
hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$2"
trap 'hdiutil detach "$mount"' EXIT
codesign --verify --strict "$mount/OpenScribe.app"
lipo -verify_arch arm64 "$mount/OpenScribe.app/Contents/MacOS/openscribe"
test "$(readlink "$mount/Applications")" = /Applications
