#!/usr/bin/env bash
# スクリプト実行の速さの測定（ADR 0096 決定 6、Issue #1114）。
# 使い方（リポジトリの根で）: bash examples/15-script-bench/measure.sh [sigil の実行ファイル]
# 既定の実行ファイルは target/release/sigil（`cargo build --release` で作る）。
# 環境変数: RUNS（測る回数、既定 5）・LINES（標準入力の行数、既定 100000）・N（整数の反復の回数、既定 1000000）。
set -euo pipefail

SIGIL=${1:-target/release/sigil}
DIR=examples/15-script-bench
RUNS=${RUNS:-5}
LINES=${LINES:-100000}
N=${N:-1000000}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
awk -v n="$LINES" 'BEGIN { for (i = 0; i < n; i++) print "line " i }' > "$tmp/input.txt"

# 1 回の実行時間（ミリ秒、小数 1 桁）を $RUNS 回測り、中央値を出す。標準出力は捨てる。
# 引数: 標準入力に使うファイル（無ければ /dev/null）、続けてコマンド。
median_ms() {
  local input=$1
  shift
  local times=() i s e
  for ((i = 0; i < RUNS; i++)); do
    s=$(date +%s%N)
    # 実行が失敗したら測定を止める（失敗した実行の時間を表に出さない。Issue #1208）。
    if ! "$@" < "$input" > /dev/null 2> "$tmp/stderr"; then
      echo "測定の実行が失敗した: $*" >&2
      cat "$tmp/stderr" >&2
      exit 1
    fi
    e=$(date +%s%N)
    times+=($(((e - s) / 1000)))
  done
  printf '%s\n' "${times[@]}" | sort -n | awk -v r="$RUNS" '{ v[NR] = $1 } END { printf "%.1f", v[int((r + 1) / 2)] / 1000 }'
}

run_row() {
  local name=$1 input=$2
  shift 2
  local check run
  check=$(median_ms /dev/null "$SIGIL" check --root "$DIR" "$DIR/$name.sigil")
  run=$(median_ms "$input" "$@")
  printf '| %s | %s | %s |\n' "$name" "$run" "$check"
}

echo "- sigil: $("$SIGIL" --version 2>/dev/null || echo '(版の表示なし)')、コミット: $(git rev-parse --short HEAD 2>/dev/null || echo '?')"
echo "- OS: $(uname -sr)、CPU: $(grep -m1 'model name' /proc/cpuinfo 2>/dev/null | cut -d: -f2- | sed 's/^ //') ($(nproc) 論理コア)"
echo "- 測る回数: $RUNS（中央値）、標準入力: $LINES 行、整数の反復: $N 回"
echo
echo '| 基準 | 実行（ミリ秒、中央値） | `sigil check`（ミリ秒、中央値） |'
echo '|---|---|---|'
run_row args /dev/null "$SIGIL" --root "$DIR" --raw-argv --allow console --allow env.args "$DIR/args.sigil" a b c
run_row stdin_count "$tmp/input.txt" "$SIGIL" --root "$DIR" --allow console "$DIR/stdin_count.sigil"
run_row int_loop /dev/null "$SIGIL" --root "$DIR" --allow console --allow env.args "$DIR/int_loop.sigil" "$N"
