#!/usr/bin/env bash
# 対話実行の速さの測定（ADR 0097 決定 6、Issue #1135）。
# 使い方（リポジトリの根で）: bash examples/16-repl-bench/measure.sh [sigil の実行ファイル]
# 既定の実行ファイルは target/release/sigil（`cargo build --release` で作る）。
# 環境変数: RUNS（測る回数、既定 5）・DEFS（溜める定義 `fn` の数の並び、既定 "0 10 100"）・LETS（溜める `let` の数の並び、
# 既定 "100"）・N（整数の反復の回数、既定 1000000）。
#
# 測り方: `sigil repl` を 1 つ起動して標準入力へ入力を送り、**標準出力に値が出るまでの壁時計の時間**を 1 入力の応答とする
# （対話で使う人が待つ時間そのもの。プロセスの起動と終了は含まない）。測る入力の前に溜める定義は、まとめて送って、
# 同期の式（`1 + 1`）の値が返るまでの時間（溜めるのに要した時間）を別に記録する。測る回数ぶんセッションを作り直し、
# 中央値を出す。`sigil check` は同じ内容のファイルで別に測る。検査を省く経路や別の実行器は使わない（公開の `sigil` の呼び出しだけ）。
set -euo pipefail

SIGIL=${1:-target/release/sigil}
RUNS=${RUNS:-5}
DEFS=${DEFS:-"0 10 100"}
LETS=${LETS:-"100"}
N=${N:-1000000}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

now() { date +%s%N; }
# マイクロ秒の並びから中央値（ミリ秒、小数 1 桁）を出す。
median_us() {
  printf '%s\n' "$@" | sort -n | awk -v r="$#" '{ v[NR] = $1 } END { printf "%.1f", v[int((r + 1) / 2)] / 1000 }'
}

# i 番目の定義（1 引数の整数の関数）。
def() {
  printf 'fn d%s(x: Int) -> Int\n  intent "基準の定義"\n  requires none\n  ensures none\n  effects none\n{\n  return x + %s;\n}\n' "$1" "$1"
}

# 整数の反復の関数（ADR 0097 決定 6 の基準 3。`examples/15-script-bench/int_loop.sigil` と同じ反復）。
spin_def() {
  cat <<'SIGIL'
fn spin(n: Int) -> Int
  intent "n 回の整数の反復で和を取る（実行器の計算の速さを測る基準）"
  requires n >= 0
  ensures none
  effects none
{
  let mut i = 0;
  let mut sum = 0;
  while i < n {
    sum = (sum + i * i) % 1000003;
    i = i + 1;
  }
  return sum;
}
SIGIL
}

# 1 つのセッションで、前もって送る入力（$1 のファイル）を処理させ、同期の式 `1 + 1` の値が返るまでの時間と、
# そのあとに送る式（$2）の値が返るまでの時間（どちらもマイクロ秒）を「同期 応答」の形で出す。
session() {
  local setup=$1 expr=$2 w r s0 s1 s2
  coproc REPL { "$SIGIL" repl 2> /dev/null; }
  w=${REPL[1]}
  r=${REPL[0]}
  s0=$(now)
  { cat "$setup"; echo '1 + 1'; } >&"$w"
  read -r -t 1800 -u "$r" _ || { echo "同期の式の値が返らない" >&2; exit 1; }
  s1=$(now)
  echo "$expr" >&"$w"
  read -r -t 1800 -u "$r" _ || { echo "測る式の値が返らない" >&2; exit 1; }
  s2=$(now)
  eval "exec $w>&-"
  wait "$REPL_PID" || true
  echo "$(((s1 - s0) / 1000)) $(((s2 - s1) / 1000))"
}

# $RUNS 回測って、同期・応答それぞれの中央値（ミリ秒）を「同期 応答」の形で出す。
medians() {
  local setup=$1 expr=$2 syncs=() resps=() i out
  for ((i = 0; i < RUNS; i++)); do
    out=$(session "$setup" "$expr")
    syncs+=("${out% *}")
    resps+=("${out#* }")
  done
  echo "$(median_us "${syncs[@]}") $(median_us "${resps[@]}")"
}

# `sigil check` の時間（ミリ秒、中央値）。定義 $1 個と main を持つファイルを検査する。
check_ms() {
  local d=$1 i times=() s e
  mkdir -p "$tmp/root"
  {
    printf 'module repl_bench\n  targets server\n  trust none\n\n'
    for ((i = 0; i < d; i++)); do def "$i"; echo; done
    printf 'pub fn main() -> Int\n  intent "基準"\n  requires none\n  ensures none\n  effects none\n{\n  return 1 + 1;\n}\n'
  } > "$tmp/root/repl_bench.sigil"
  for ((i = 0; i < RUNS; i++)); do
    s=$(now)
    "$SIGIL" check --root "$tmp/root" "$tmp/root/repl_bench.sigil" > /dev/null
    e=$(now)
    times+=($(((e - s) / 1000)))
  done
  median_us "${times[@]}"
}

echo "- sigil: $("$SIGIL" --version 2> /dev/null || echo '(版の表示なし)')、コミット: $(git rev-parse --short HEAD 2> /dev/null || echo '?')"
echo "- OS: $(uname -sr)、CPU: $(grep -m1 'model name' /proc/cpuinfo 2> /dev/null | cut -d: -f2- | sed 's/^ //') ($(nproc) 論理コア)"
echo "- 測る回数: $RUNS（中央値）、溜める定義: $DEFS、溜める let: $LETS、整数の反復: $N 回"
echo
echo '### 基準 1・2: 定義を溜めたセッションでの 1 入力（`3 + 4`）の応答'
echo
echo '| 定義の数 | 溜めるのに要した時間（ミリ秒） | 1 入力あたり（ミリ秒） | 1 入力の応答（ミリ秒） | `sigil check`（ミリ秒） |'
echo '|---|---|---|---|---|'
for d in $DEFS; do
  : > "$tmp/setup.txt"
  for ((i = 0; i < d; i++)); do def "$i" >> "$tmp/setup.txt"; done
  read -r sync resp <<< "$(medians "$tmp/setup.txt" '3 + 4')"
  per=$(awk -v s="$sync" -v d="$d" 'BEGIN { printf "%.1f", s / (d + 1) }')
  printf '| %s | %s | %s | %s | %s |\n' "$d" "$sync" "$per" "$resp" "$(check_ms "$d")"
done
echo
echo '※ 「溜めるのに要した時間」は、定義をまとめて送って同期の式の値が返るまでの時間で、入力は（定義の数 + 1）回。「1 入力あたり」はそれを（定義の数 + 1）で割った平均。定義 0 個の行は、同期の式 1 回の応答（セッションの最初の入力）。'
echo
echo '### 基準 2 の補足: `let` を溜めたセッションでの 1 入力（`3 + 4`）の応答'
echo
echo '| `let` の数 | 溜めるのに要した時間（ミリ秒） | 1 入力あたり（ミリ秒） | 1 入力の応答（ミリ秒） |'
echo '|---|---|---|---|'
for l in $LETS; do
  : > "$tmp/lets.txt"
  for ((i = 0; i < l; i++)); do echo "let v$i = $i;" >> "$tmp/lets.txt"; done
  read -r sync resp <<< "$(medians "$tmp/lets.txt" '3 + 4')"
  per=$(awk -v s="$sync" -v d="$l" 'BEGIN { printf "%.1f", s / (d + 1) }')
  printf '| %s | %s | %s | %s |\n' "$l" "$sync" "$per" "$resp"
done
echo
echo '### 基準 3: 整数の反復の式'
echo
echo '| 入力 | 応答（ミリ秒、中央値） |'
echo '|---|---|'
spin_def > "$tmp/spin.txt"
read -r _ one <<< "$(medians "$tmp/spin.txt" 'spin(1)')"
read -r _ many <<< "$(medians "$tmp/spin.txt" "spin($N)")"
printf '| `spin(1)` | %s |\n' "$one"
printf '| `spin(%s)` | %s |\n' "$N" "$many"
echo
awk -v a="$one" -v b="$many" -v n="$N" 'BEGIN { printf "反復の実行の分（差）: %.1f ミリ秒、1 反復あたり約 %.2f マイクロ秒\n", b - a, (b - a) * 1000 / n }'
