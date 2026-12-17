#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
root="$stage/snowman"
install -Dm755 src-tauri/target/release/snowman "$root/snowman"
install -Dm644 src-tauri/icons/launcher.svg "$root/snowman.svg"
install -Dm644 packaging/arch/snowman.desktop "$root/snowman.desktop"
install -Dm644 README.md "$root/README.md"
tar --zstd -C "$stage" -cf "snowman-linux-$(uname -m).tar.zst" snowman
