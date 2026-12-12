#!/usr/bin/env bash
# 対話実行の 1 入力の固定費を、段ごとに計る（Issue #1141、ADR 0098 決定 1）。
# 計時は src/project/phase_timing_1141.rs（計時専用の試験。製品の動作は変えない）。表を標準出力へ出す。
#
# 環境変数: RUNS（繰り返し回数、既定 5。中央値を出す）、COUNTS（利用者の関数の数、既定 "0 10 50"）、
#           SIZES（関数 1 つの文の数、既定 "1 10 50"）。
# 使い方（リポジトリの根で）: bash examples/16-repl-bench/phases.sh
set -eu
cd "$(dirname "$0")/../.."
export PHASE_RUNS="${RUNS:-5}"
export PHASE_COUNTS="${COUNTS:-0 10 50}"
export PHASE_SIZES="${SIZES:-1 10 50}"
cargo test --release --lib phase_timing_1141 -- --nocapture --test-threads=1 2>&1 | grep '^|'
