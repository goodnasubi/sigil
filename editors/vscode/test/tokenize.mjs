// TextMate 文法のトークン化検証。
// 使い方: npm install && node test/tokenize.mjs [検証する .sigil ファイル...]
// 引数のファイルは全行トークン化できることだけを確認し、
// 組み込みサンプルでは代表トークンのスコープを assert する。
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const textmate = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");
const wasmPath = require.resolve("vscode-oniguruma/release/onig.wasm");
await oniguruma.loadWASM(readFileSync(wasmPath).buffer);

const grammarPath = new URL("../syntaxes/sigil.tmLanguage.json", import.meta.url);
const grammarJson = readFileSync(grammarPath, "utf8");
JSON.parse(grammarJson);

const registry = new textmate.Registry({
  onigLib: Promise.resolve({
    createOnigScanner: (patterns) => new oniguruma.OnigScanner(patterns),
    createOnigString: (s) => new oniguruma.OnigString(s),
  }),
  loadGrammar: async (scopeName) =>
    scopeName === "source.sigil" ? textmate.parseRawGrammar(grammarJson, grammarPath.pathname) : null,
});
const grammar = await registry.loadGrammar("source.sigil");
if (!grammar) throw new Error("文法を読み込めなかった");

function tokenize(text) {
  let ruleStack = null;
  const lines = [];
  for (const line of text.split("\n")) {
    const r = grammar.tokenizeLine(line, ruleStack);
    ruleStack = r.ruleStack;
    lines.push(
      r.tokens.map((t) => ({ text: line.substring(t.startIndex, t.endIndex), scopes: t.scopes })),
    );
  }
  return lines;
}

const sample = [
  "// コメント",
  "module examples.read_port",
  "  targets server",
  "  trust none",
  "",
  "type Port = Int where 1 <= self && self <= 65535;",
  "",
  "fn read_port(path: Path) -> Result<Port, ReadPortError>",
  '  intent "ポート番号として返す\\n"',
  "  requires !path.is_empty()",
  "  ensures none",
  "  effects fs.read",
  "{",
  "  let text = fs.read(&path)?;",
  "  return match parse_int(text) {",
  "    Ok(n) => n,",
  "    Err(_) => 0x10 + 0b1010,",
  "  };",
  "}",
].join("\n");

const flat = tokenize(sample).flat();
const expectations = [
  ["// コメント", "comment.line.double-slash.sigil"],
  ["module", "keyword.control.module.sigil"],
  ["examples.read_port", "entity.name.namespace.sigil"],
  ["server", "support.constant.target.sigil"],
  ["Port", "entity.name.type.sigil"],
  ["Int", "support.type.sigil"],
  ["where", "keyword.other.contract.sigil"],
  ["self", "variable.language.sigil"],
  ["65535", "constant.numeric.integer.sigil"],
  ["read_port", "entity.name.function.sigil"],
  ["intent", "keyword.other.contract.sigil"],
  ["\\n", "constant.character.escape.sigil"],
  ["is_empty", "entity.name.function.method.sigil"],
  ["effects", "keyword.other.contract.sigil"],
  ["fs.read", "support.type.effect.sigil"],
  ["let", "storage.modifier.sigil"],
  ["return", "keyword.control.sigil"],
  ["match", "keyword.control.sigil"],
  ["Ok", "support.constant.variant.sigil"],
  ["_", "variable.language.underscore.sigil"],
  ["0x10", "constant.numeric.hex.sigil"],
  ["0b1010", "constant.numeric.binary.sigil"],
];
let failed = 0;
for (const [text, scope] of expectations) {
  const hit = flat.some((t) => t.text === text && t.scopes.includes(scope));
  if (!hit) {
    failed++;
    console.error(`NG: "${text}" に ${scope} が付いていない`);
  }
}
// 閉じ忘れた文字列は行末で終了し、次行を取り込まない（ADR 0009 決定 6）
const unterminated = tokenize('let message = "unfinished\nlet answer = 42;');
const nextLine = unterminated[1];
if (nextLine.some((t) => t.scopes.includes("string.quoted.double.sigil"))) {
  failed++;
  console.error("NG: 閉じ忘れた文字列が次行まで続いている");
}
if (!nextLine.some((t) => t.text === "let" && t.scopes.includes("storage.modifier.sigil"))) {
  failed++;
  console.error("NG: 閉じ忘れた文字列の次行が通常コードとして扱われていない");
}

if (failed > 0) process.exit(1);
console.log(`組み込みサンプル: ${expectations.length} 件のスコープ確認に合格`);

for (const file of process.argv.slice(2)) {
  const lines = tokenize(readFileSync(file, "utf8"));
  const tokens = lines.flat().length;
  console.log(`${file}: ${lines.length} 行 / ${tokens} トークン`);
}
