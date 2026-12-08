# ui_programs_896

`tests/ui_stage6_896.rs`（Node.js の fake DOM）と `tests/ui_browser_896.rs`（実ブラウザ）が共有する、
P2-2 段 6（Issue #896）の入力検証例（`validation.sigil`）と一覧更新例（`list.sigil`）。
`sigil build --emit js --ui --root . app/main.sigil start -o out.mjs` の形で生成する（入口は `start`）。
