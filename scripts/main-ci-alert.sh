#!/usr/bin/env bash
# main の CI（全量 test を含む）の失敗を、Issue で知らせる（Issue #1033）。
#
# 背景: Pull Request の CI は全量 test を実行しない（所要約 1.5 時間のため。gate は速いテストだけ）。全量はマージ後の main
# の CI でだけ走るので、main が赤くなっても誰も見に行かなければ気づけない（2026-12-08 の件は約 2 日気づかれなかった）。
#
# 動き（Issue 1 件で追う。ラベル ci:main-red）:
#   - 対象の run が failure / timed_out で、開いている ci:main-red の Issue が無い → Issue を作る。
#   - あれば、その run が未記録のときだけコメントを足す（同じ run は 1 回だけ）。
#   - 対象の run が success で、開いている Issue がある → 復旧のコメントを足して閉じる。ただし run のコミットが、Issue に記録された
#     すべての失敗のコミットと同じか先でなければ閉じない（古いコミットの success run の再実行で誤って閉じないため）。
#   - cancelled / skipped などは何もしない（結論が出ていない）。
#
# 使い方:
#   scripts/main-ci-alert.sh [--run <run id>] [--dry-run]
#   --run を省くと main の最新の完了済みの push の run（cancelled / skipped を除く）を使う。--dry-run は書き込まず、することを表示する。
# 環境変数: GH_TOKEN（gh 用）、GITHUB_REPOSITORY（owner/repo。既定 goodnasubi/sigil）。
# Issue には run の ID・URL・コミットの SHA・失敗したジョブ名だけを書く（コミットメッセージや作者の文字列は書かない）。
set -euo pipefail

repo="${GITHUB_REPOSITORY:-goodnasubi/sigil}"
label="ci:main-red"
run_id=""
dry=0
while [ $# -gt 0 ]; do
  case "$1" in
    --run) run_id="${2:?--run には run ID が要る}"; shift 2 ;;
    --dry-run) dry=1; shift ;;
    *) echo "未知の引数: $1" >&2; exit 2 ;;
  esac
done
case "$run_id" in ''|*[!0-9]*) [ -z "$run_id" ] || { echo "run ID は数字" >&2; exit 2; } ;; esac

api() { gh api "$@"; }

if [ -z "$run_id" ]; then
  run_id="$(api "repos/$repo/actions/workflows/ci.yml/runs?branch=main&event=push&status=completed&per_page=20" \
    --jq '[.workflow_runs[] | select(.conclusion=="success" or .conclusion=="failure" or .conclusion=="timed_out")][0].id // empty')"
  if [ -z "$run_id" ]; then
    echo "対象の完了済みの run が無い"
    exit 0
  fi
fi

read -r conclusion branch sha url < <(api "repos/$repo/actions/runs/$run_id" \
  --jq '[.conclusion // "none", .head_branch, .head_sha, .html_url] | @tsv')
if [ "$branch" != "main" ]; then
  echo "run $run_id は main ではない（$branch）。何もしない"
  exit 0
fi
echo "run $run_id: 結論 $conclusion（$sha）"

jobs_tsv="$(api "repos/$repo/actions/runs/$run_id/jobs?per_page=100" \
  --jq '.jobs[] | select(.conclusion=="failure" or .conclusion=="timed_out" or .conclusion=="cancelled") | [.id, .conclusion, .name] | @tsv')"

# 失敗（failure・timed_out）と、キャンセルされたジョブ（cancelled）を分ける（Issue #1375）。cancelled のジョブは、
# 注釈（check-runs annotations）にランナー未割当（The job was not acquired by Runner）とあれば、容量不足などのインフラ要因で、
# コードやテストの失敗ではない。注釈の文字列そのものは Issue に書かず、ジョブ名と分類の定型文だけを書く。
failed_jobs=""
cancelled_jobs=""
while IFS=$'\t' read -r job_id job_conclusion job_name; do
  [ -n "$job_id" ] || continue
  case "$job_conclusion" in
    cancelled)
      note=""
      if api "repos/$repo/check-runs/$job_id/annotations?per_page=100" --jq '.[].message' 2>/dev/null \
          | grep -qiF "was not acquired by Runner"; then
        note="（ランナー未割当: GitHub のランナーが確保できなかったインフラ要因で、コードやテストの失敗ではない）"
      fi
      cancelled_jobs="${cancelled_jobs:+$cancelled_jobs, }$job_name$note"
      ;;
    *) failed_jobs="${failed_jobs:+$failed_jobs, }$job_name" ;;
  esac
done <<< "$jobs_tsv"
job_lines="- 失敗したジョブ: ${failed_jobs:-（なし）}"
[ -n "$cancelled_jobs" ] && job_lines="$job_lines
- キャンセルされたジョブ: $cancelled_jobs"
[ -z "$failed_jobs" ] && [ -z "$cancelled_jobs" ] && job_lines="- 失敗したジョブ: （ジョブの結論を取得できなかった）"

open_issue="$(api "repos/$repo/issues?state=open&labels=$label&per_page=1" --jq '.[0].number // empty')"

do_write() {
  if [ "$dry" -eq 1 ]; then echo "[dry-run] $*"; else "$@"; fi
}

case "$conclusion" in
  failure|timed_out)
    body="main の CI が失敗しました。

- run: $url
- コミット: $sha
$job_lines

全量 test は Pull Request では走らず、マージ後の main の CI でだけ走ります。原因の PR を切り分け、修正する Issue または PR を立ててください。この Issue は、main の CI が success になると自動で閉じます（scripts/main-ci-alert.sh、Issue #1033）。"
    if [ -z "$open_issue" ]; then
      echo "開いている $label の Issue が無い: 作る"
      if [ "$dry" -eq 1 ]; then
        echo "[dry-run] ラベル $label を用意し、Issue「main の CI が失敗している」を作る"
        printf '%s\n' "$body" | sed 's/^/[dry-run] | /'
      else
        api -X POST "repos/$repo/labels" -f name="$label" -f color="d73a4a" \
          -f description="main の CI が赤い（自動）" >/dev/null 2>&1 || true
        printf '%s' "$body" > "${TMPDIR:-/tmp}/main-ci-alert-body.$$"
        api -X POST "repos/$repo/issues" -f title="main の CI が失敗している" \
          -F body=@"${TMPDIR:-/tmp}/main-ci-alert-body.$$" -f "labels[]=$label" --jq '.html_url'
        rm -f "${TMPDIR:-/tmp}/main-ci-alert-body.$$"
      fi
    else
      # 同じ run は 1 回だけ記録する（本文・コメントに run の URL があれば済み）
      seen="$(api "repos/$repo/issues/$open_issue" --jq '.body // ""' | grep -cF "$url" || true)"
      seen_c="$(api --paginate "repos/$repo/issues/$open_issue/comments?per_page=100" --jq '.[].body' | grep -cF "$url" || true)"
      if [ "$seen" -gt 0 ] || [ "$seen_c" -gt 0 ]; then
        echo "Issue #$open_issue に run $run_id は記録済み: 何もしない"
      else
        echo "Issue #$open_issue へ run $run_id を追記する"
        if [ "$dry" -eq 1 ]; then
          printf '%s\n' "$body" | sed 's/^/[dry-run] | /'
        else
          printf '%s' "$body" > "${TMPDIR:-/tmp}/main-ci-alert-body.$$"
          api -X POST "repos/$repo/issues/$open_issue/comments" -F body=@"${TMPDIR:-/tmp}/main-ci-alert-body.$$" --jq '.html_url'
          rm -f "${TMPDIR:-/tmp}/main-ci-alert-body.$$"
        fi
      fi
    fi
    ;;
  success)
    if [ -n "$open_issue" ]; then
      # 古いコミットの success run（再実行など）で、現在の障害を閉じない。
      # Issue に記録された失敗のコミットすべてに対し、この run のコミットが同じか先（子孫）であるときだけ閉じる。
      fail_shas="$( { api "repos/$repo/issues/$open_issue" --jq '.body // ""'
                      api --paginate "repos/$repo/issues/$open_issue/comments?per_page=100" --jq '.[].body'; } \
        | sed -n 's/^- コミット: \([0-9a-f]\{40\}\)$/\1/p' | sort -u)"
      if [ -z "$fail_shas" ]; then
        echo "Issue #$open_issue に失敗のコミットの記録が無い: 新旧を比べられないので閉じない"
        exit 0
      fi
      for fsha in $fail_shas; do
        rel="$(api "repos/$repo/compare/$fsha...$sha" --jq '.status' 2>/dev/null || echo unknown)"
        case "$rel" in
          ahead|identical) ;;
          *)
            echo "run $run_id のコミット $sha は、記録された失敗 $fsha より先ではない（$rel）: 閉じない"
            exit 0
            ;;
        esac
      done
      echo "main の CI が復旧: Issue #$open_issue を閉じる"
      do_write api -X POST "repos/$repo/issues/$open_issue/comments" \
        -f body="main の CI が success になりました（$url、コミット $sha）。この Issue を閉じます。"
      do_write api -X PATCH "repos/$repo/issues/$open_issue" -f state=closed -f state_reason=completed
    else
      echo "success で、開いている $label の Issue も無い: 何もしない"
    fi
    ;;
  *)
    echo "結論が $conclusion: 何もしない"
    ;;
esac
