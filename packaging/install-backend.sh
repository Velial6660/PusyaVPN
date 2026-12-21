#!/usr/bin/env bash
set -euo pipefail
image=$(realpath "${1:?Specify the PusyaVPN AppImage}")
(( EUID != 0 )) || { echo "Run without sudo" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
"$image" --appimage-extract 'usr/lib/pusyavpn/*'
cd squashfs-root/usr/lib/pusyavpn
for file in helper fptn-client-cli; do
    [[ -s $file && ! -L $file ]]
done
sudo install -d -o root -g root -m755 /usr/lib/pusyavpn
sudo install -o root -g root -m755 helper fptn-client-cli /usr/lib/pusyavpn/
