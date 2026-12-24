#!/bin/sh
# Sigil プレビュー版（Linux / macOS）。導入は対象の Release 公開後に有効です。
# sh install.sh
# SIGIL_VERSION=v0.1.0-preview.1 SIGIL_INSTALL_DIR="$HOME/.local/bin" sh install.sh
# SIGIL_DRY_RUN=1 sh install.sh  # 取得・配置せず対象を確認
set -eu

version=${SIGIL_VERSION:-v0.1.0-preview.1}
dest=${SIGIL_INSTALL_DIR:-"$HOME/.local/bin"}
platform="$(uname -s)/$(uname -m)"
case "$platform" in
    Linux/x86_64)  target=x86_64-unknown-linux-musl ;;
    Darwin/x86_64) target=x86_64-apple-darwin ;;
    Darwin/arm64)  target=aarch64-apple-darwin ;;
    *) echo "未対応の環境です: $platform" >&2; exit 1 ;;
esac

base="https://github.com/goodnasubi/sigil/releases/download/$version"
asset="sigil-$target.tar.gz"
printf '対象: %s\n取得元: %s/%s\n配置先: %s/sigil\n' "$target" "$base" "$asset" "$dest"
if [ "${SIGIL_DRY_RUN:-0}" = 1 ]; then
    exit 0
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "$base/$asset" -o "$tmp/$asset"
curl -fsSL "$base/checksums.txt" -o "$tmp/checksums.txt"

# release.yml の sha256sum 出力から対象の行を一意に選ぶ。
expected=$(awk -v name="$asset" '{ sub(/\r$/, "") } NF == 2 && $2 == name { print tolower($1) }' "$tmp/checksums.txt")
if [ -z "$expected" ]; then
    echo "checksums.txt に $asset の行がありません。" >&2
    exit 1
fi
if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum < "$tmp/$asset")
else
    actual=$(shasum -a 256 < "$tmp/$asset")
fi
if [ "$expected" != "${actual%% *}" ]; then
    echo "チェックサムが一致しません。" >&2
    exit 1
fi

tar -xzf "$tmp/$asset" -C "$tmp" sigil
mkdir -p "$dest"
install -m 755 "$tmp/sigil" "$dest/sigil"
"$dest/sigil" --version
case ":$PATH:" in
    *":$dest:"*) ;;
    *) printf '%s を PATH に追加してください。\n' "$dest" ;;
esac
