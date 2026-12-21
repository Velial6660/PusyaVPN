#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
version=$(node -p "require('./app/src-tauri/tauri.conf.json').version")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
sed "s/^pkgver=.*/pkgver=$version/" packaging/arch/PKGBUILD > "$work/PKGBUILD"
usr="$work/root/usr"
install -Dm755 app/src-tauri/target/release/pusyavpn "$usr/bin/pusyavpn"
install -Dm755 ports/linux/build-pusyavpn/src/fptn-client/fptn-client-cli "$usr/lib/pusyavpn/fptn-client-cli"
install -Dm755 ports/linux/pusya_helper.py "$usr/lib/pusyavpn/helper"
install -Dm644 packaging/arch/pusyavpn.desktop "$usr/share/applications/pusyavpn.desktop"
for size in 32 64 128 256 512; do
    case "$size" in
        256) icon=128x128@2x ;;
        512) icon=icon ;;
        *) icon="${size}x${size}" ;;
    esac
    install -Dm644 "app/src-tauri/icons/$icon.png" "$usr/share/icons/hicolor/${size}x${size}/apps/pusyavpn.png"
done
install -Dm644 ports/linux/LICENSE "$usr/share/licenses/pusyavpn/FPTN"
mkdir -p dist
export PKGDEST="$PWD/dist"
cd "$work"
makepkg --force --clean --nodeps
