#!/usr/bin/env bash
# AI 実測（U0）: Claude Code の非対話実行（claude -p）で 1 課題 1 試行を行い、採点用の記録を残す。
# 使い方（リポジトリの根で）: scripts/agent-benchmark-claude.sh <課題ID> <試行ディレクトリ> [モデル別名]
#   例: scripts/agent-benchmark-claude.sh S1 /tmp/agent-bench/S1-1 sonnet
# 前提: python3、claude（Claude Code）、ビルド済みの sigil（SIGIL か target/release/sigil）。
# 条件（docs/agent-benchmark/protocol.md）: 与える文書は README.md と llms.txt だけ（環境変数 WITH_LLMS_FULL=1 なら llms-full.txt も。条件 B）、検査の実行回数の上限 MAX_CHECKS（既定 25）、
# 制限時間 TIME_LIMIT 秒（既定 1200）、ターン数の上限 MAX_TURNS（既定 60）。上限に達した試行は打ち切りとして数える。
set -u
task="${1:?課題ID}"; dir="${2:?試行ディレクトリ}"; model="${3:-sonnet}"
root="$(cd "$(dirname "$0")/.." && pwd)"
sigil="${SIGIL:-$root/target/release/sigil}"
sigil="$(cd "$(dirname "$sigil")" && pwd)/$(basename "$sigil")"  # 試行ディレクトリへ移る前に絶対化する
max_checks="${MAX_CHECKS:-25}"; time_limit="${TIME_LIMIT:-1200}"; max_turns="${MAX_TURNS:-60}"
extra=(); [ "${WITH_LLMS_FULL:-}" = 1 ] && extra=(--with-llms-full)  # 条件 B（Issue #1282・#1284）
python3 "$root/scripts/agent-benchmark.py" setup "$task" "$dir" --sigil "$sigil" "${extra[@]}" >/dev/null || exit 2
export SIGIL_REAL="$sigil"
prompt="$(cat <<P
作業ディレクトリ（いまのカレントディレクトリ）の TASK.md が課題です。まず docs/README.md と docs/llms.txt（docs/llms-full.txt があればそれも）を読み、TASK.md の指示に従って解を作ってください。
- 作業はこのディレクトリの中だけで行い、外のファイルは読み書きしないでください。ファイルの閲覧・作成は Read / Write / Edit / Glob / Grep ツールで行い、シェルは使えるコマンドを 1 回に 1 つだけ（; や && や | でつながない）実行してください。
- sigil は ./bin/sigil だけを使ってください（直接 sigil を呼ばない）。
- 検査の実行（./bin/sigil の呼び出し）は合計 ${max_checks} 回までです。上限に達したら、そこまでの解のまま終えてください。
- 終えるときは、(1) 最終状態（完成した／完成できなかった）、(2) 書いたが実在しなかった API・モジュール名があれば一覧、(3) つまずいた原因を短く報告してください。
P
)"
dir="$(cd "$dir" && pwd)"
cd "$dir" || exit 2
timeout "$time_limit" claude -p "$prompt" --model "$model" --max-turns "$max_turns" \
  --permission-mode acceptEdits --strict-mcp-config --disable-slash-commands --setting-sources project \
  --allowedTools "Read" "Write" "Edit" "Glob" "Grep" "Bash(./bin/sigil:*)" "Bash(printf:*)" "Bash(echo:*)" "Bash(cat:*)" "Bash(ls:*)" "Bash(pwd:*)" \
  --output-format json > "$dir/.bench/claude-result.json" 2> "$dir/.bench/claude-stderr.txt" < /dev/null
echo "$?" > "$dir/.bench/claude-exit"
