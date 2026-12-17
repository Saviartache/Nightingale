#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.."
case "$(rustc --print host-tuple)" in
    aarch64-apple-darwin) package=Nightingale-macos-arm64.zip ;;
    x86_64-unknown-linux-gnu) package=Nightingale-linux-x64.tar.gz ;;
    x86_64-pc-windows-*) package=Nightingale.exe ;;
    *) echo "Supported release hosts: macOS ARM64, Linux x64 and Windows x64." >&2; exit 1 ;;
esac

metadata=$(cargo metadata --format-version 1 --no-deps --locked)
version=$(jq -er '.packages[0].version' <<< "$metadata" | tr -d '\r')
id=$(jq -er '.packages[0].id' <<< "$metadata" | tr -d '\r')
# Read the executable and its matching OUT_DIR from this build, including cache hits.
artifacts=$(cargo build --locked --workspace --message-format=json-render-diagnostics "$@" |
    jq -ne --arg id "$id" '
        [inputs | select(.package_id == $id)] |
        {icons: (.[] | .out_dir // empty),
         binary: (.[] | select(.target.name == "Nightingale") | .executable // empty)}')
binary=$(jq -er .binary <<< "$artifacts" | tr -d '\r')
icons=$(jq -er .icons <<< "$artifacts" | tr -d '\r')
license=vendor/rust-ui-kit/assets/fonts/LICENSE.md
mkdir -p dist
stage=$(mktemp -d dist/.nightingale.XXXXXXXX)
locked=false
cleanup() {
    if [[ "$locked" == true ]]; then
        if [[ -d "$stage/previous.app" && ! -e dist/Nightingale.app ]]; then
            mv "$stage/previous.app" dist/Nightingale.app
        fi
        rmdir dist/.nightingale.lock
    fi
    rm -rf -- "$stage"
}
trap cleanup EXIT

package_macos() {
    local app="$stage/Nightingale.app" dest=dist/Nightingale.app
    local contents="$app/Contents"
    [[ "$(lipo -archs "$binary")" == arm64 ]]
    mkdir -p "$contents/MacOS" "$contents/Resources"
    install -m 755 "$binary" "$contents/MacOS/Nightingale"
    install -m 644 "$license" "$contents/Resources/FONT-LICENSE.md"
    iconutil -c icns "$icons/nightingale.iconset" -o "$contents/Resources/nightingale.icns"
    plutil -convert xml1 -o "$contents/Info.plist" scripts/packaging/Info.plist
    plutil -insert CFBundleVersion -string "$version" "$contents/Info.plist"
    plutil -insert CFBundleShortVersionString -string "$version" "$contents/Info.plist"
    plutil -lint "$contents/Info.plist"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ditto -c -k --norsrc --keepParent "$app" "$stage/$package"

    # Keep the last working build until its replacement has passed verification.
    mkdir dist/.nightingale.lock
    locked=true
    [[ ! -L "$dest" ]]
    if [[ -e "$dest" ]]; then
        [[ -f "$dest/Contents/MacOS/Nightingale" ]]
        mv "$dest" "$stage/previous.app"
    fi
    mv "$app" "$dest"
    echo "Created $dest"
}

package_linux() {
    file -b "$binary" | grep -q 'ELF 64-bit .*x86-64'
    install -m 755 "$binary" "$stage/nightingale"
    install -m 644 scripts/packaging/nightingale.desktop "$icons/nightingale.png" "$stage/"
    install -m 644 "$license" "$stage/FONT-LICENSE.md"
    desktop-file-validate "$stage/nightingale.desktop"
    tar -czf "$stage/$package" -C "$stage" nightingale nightingale.desktop nightingale.png FONT-LICENSE.md
}

case "$package" in
    *.zip) package_macos ;;
    *.tar.gz) package_linux ;;
    *.exe) cp "$(cygpath -u "$binary")" "$stage/$package" ;;
esac
mv -f "$stage/$package" "dist/$package"
echo "Created dist/$package"
