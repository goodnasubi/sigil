#!/bin/sh
# リポジトリ直下から sh scripts/test-install.sh
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export FIXTURE="$tmp" SIGIL_INSTALL_DIR="$tmp/bin dir" SIGIL_DRY_RUN=1
export PATH="$tmp:$PATH"
unset SIGIL_VERSION
cat > "$tmp/uname" <<'SH'
#!/bin/sh
case "$1" in
    -s) echo "$OS_NAME" ;;
    -m) echo "$CPU" ;;
esac
SH
cat > "$tmp/curl" <<'SH'
#!/bin/sh
set -eu
[ "$SIGIL_DRY_RUN" = 0 ]
[ "$1" = -fsSL ] && [ "$3" = -o ] || exit 1
cp "$FIXTURE/${2##*/}" "$4"
SH
chmod +x "$tmp/uname" "$tmp/curl"
export OS_NAME CPU
base=https://github.com/goodnasubi/sigil/releases/download
check_url() {
    OS_NAME=$1 CPU=$2
    asset="sigil-$3.tar.gz"
    output=$(sh install.sh)
    printf '%s\n' "$output" | grep -Fx "取得元: $base/$4/$asset"
}
check_url Darwin arm64 aarch64-apple-darwin v0.1.0-preview.1
check_url Darwin x86_64 x86_64-apple-darwin v0.1.0-preview.1
check_url Linux x86_64 x86_64-unknown-linux-musl v0.1.0-preview.1
if CPU=arm64 sh install.sh; then exit 1; fi
export SIGIL_VERSION=v9.8.7
check_url Linux x86_64 x86_64-unknown-linux-musl v9.8.7
test ! -e "$SIGIL_INSTALL_DIR"

export SIGIL_DRY_RUN=0
printf '%s\n' '#!/bin/sh' 'test "$1" = --version' > "$tmp/sigil"
tar -czf "$tmp/$asset" -C "$tmp" sigil
hash=$(shasum -a 256 < "$tmp/$asset")
hash=${hash%% *}
mkdir "$SIGIL_INSTALL_DIR"
exe="$SIGIL_INSTALL_DIR/sigil"
echo original > "$exe"
reject() {
    echo "$1" > "$tmp/checksums.txt"
    if sh install.sh > "$tmp/log" 2>&1; then exit 1; fi
    grep -F "$2" "$tmp/log"
    grep -Fx original "$exe"
}
reject "$(printf '%064d' 0)  $asset" '一致しません'
reject "$hash  other.tar.gz" '行がありません'
echo "$hash  $asset" > "$tmp/checksums.txt"
sh install.sh
cmp "$tmp/sigil" "$exe"
