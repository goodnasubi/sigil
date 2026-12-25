# 索引の欠け（生成物）

**このファイルは `python3 scripts/api-index.py gen` が [std-index.json](std-index.json) から作る。手で直さない。**意味と読み方は [README.md](README.md)。

## 解消した欠け（U2-3）

利用側が書く名前 478 件は、すべて [std-index.json](std-index.json) の `surface`（と [std-index.md](std-index.md) の先頭の表）から**利用側の型・効果で引ける**。シグネチャと効果の正本は処理系の組み込み表（`src/stdlib.rs`）で、[surface-names.tsv](surface-names.tsv) はそこから試験が出す生成物。埋め込み標準モジュール（`sigil spec --std --json`）は実装の仕様で、対応する実装があれば `surface[].embedded` に結ぶ。

| 区分 | 件数 | 意味 |
|---|---|---|
| 利用側の型で実装に結べるもの | 381 | 同名の公開項目があり、そのシグネチャが内部表現（`Addr`）を含まない |
| 実装は内部表現（`Addr`）だけのもの | 31 | 例 `String.trim`・`console.log`・`fs.read`。`items[]` のシグネチャは `Addr` で、利用側が書く型は `surface[]` にある |
| 組み込みで実装に結べないもの | 66 | 処理系が内蔵する名前（`spec --std` に実装が無い）。`surface[]` のシグネチャと効果が唯一の記述 |

「載る」の判定: 利用側が書く名前（組み込み表の 1 行）ごとに `surface[]` に 1 項目あり、シグネチャ・効果は表のとおり。実装との対応（`embedded`）は**名前の一致**（`ns.fn` は同じ名前空間の関数、`型.メソッド` は同名のメソッド、`String`・`Int`・`List`・`Bytes`・`Path`・`Float` は対応する `std.core.*` の同名の関数、型は同名の構造体・列挙型）で、実装のシグネチャが表と一致するかまでは見ない（実装は `Addr` で書かれていて一致しない）。

## 残る欠け

### 実装はあるが利用側が書く名前ではないもの（158 件）

`spec --std` の公開項目のうち、組み込み表のどの名前にも対応しないもの。標準モジュールの内部の部品（記憶域・スケジューラ・入出力ループ・暗号の内部関数など）で、`Addr` 等の内部表現で書かれており、利用側のプログラムからは書けない・書く名前ではない。意図的に利用側の索引に載せない（`items[]` には実装の仕様として残る）。

| モジュール | 件数 | 名前 |
|---|---|---|
| `std.core.bytes` | 10 | `clone`, `cmp`, `create`, `ct_equal`, `data`, `empty`, `eq`, `free`, `from_raw`, `len` |
| `std.core.float_ops` | 1 | `parse_float` |
| `std.core.list` | 5 | `create`, `create_with_cap`, `free`, `sum_float`, `sum_int` |
| `std.core.string` | 11 | `bytes`, `clone`, `cmp`, `data`, `eq`, `free`, `from_utf8`, `len`, `new`, `new_lossy`, `valid_utf8` |
| `std.crypto` | 2 | `sha256_compress`, `sha512_compress` |
| `std.http.limits` | 1 | `defaults` |
| `std.os.alloc` | 4 | `alloc`, `enable_mt`, `free`, `live_blocks` |
| `std.os.clock` | 1 | `os_clock_realtime_seconds` |
| `std.os.env` | 1 | `lookup` |
| `std.os.io` | 21 | `io_cancel`, `io_count`, `io_forget_fd`, `io_free`, `io_loop`, `io_new`, `io_now`, `io_set_hook`, `io_sleep`, `io_sleep_until`, `io_stop`, `io_take`, `io_take_wait`, `io_wait_fd`, `shutdown_block`, `shutdown_close`, `shutdown_open`, `shutdown_prepare`, `shutdown_read`, `shutdown_restore`, `shutdown_seal` |
| `std.os.net` | 1 | `close_fd` |
| `std.os.sched` | 60 | `blocked`, `cancel_next`, `chan_new`, `chan_recv`, `chan_send`, `collect_garbage`, `deadlock_root`, `defer_drop`, `fail`, `finish_task`, `garbage_free`, `garbage_pop`, `group_cancel_next`, `group_closed`, `has_resume`, `idle`, `io_main`, `io_wait`, `lock_acquire`, `lock_new`, `lock_release`, `next_task`, `note_yield`, `op_dead`, `release`, `reserve`, `root_abort`, `root_abort_end`, `root_cancel_next`, `root_done`, `root_launch`, `root_new`, `root_result`, `roots_begin`, `roots_end`, `scope_begin`, `scope_cancel_next`, `scope_end`, `select_begin`, `select_discard`, `select_done`, `select_finish`, `select_result`, `select_wait`, `sleep`, `slot_release`, `start`, `step_end`, `stopped`, `take_resume`, `task_join`, `task_spawn`, `timeout_wait`, `tmo_cancel_next`, `tmo_fired`, `workers_join`, `workers_start`, `yield_plain`, `yield_val`, `yielded` |
| `std.os.thread` | 3 | `join`, `spawn`, `thread_main` |
| `std.pg` | 21 | `PgBackend`, `PgBudget`, `PgDecoder`, `PgFrame`, `PgIdle`, `PgPooled`, `PgProgress`, `PgBudget.accept`, `PgDecoder.feed`, `PgDecoder.finish`, `backend`, `bind`, `budget`, `decode_value`, `decoder`, `describe`, `encode_value`, `execute`, `frame`, `parse`, `sync` |
| `std.pg_scram` | 10 | `ScramError`, `ScramReply`, `credential`, `ct_base64`, `ct_proof`, `ct_signature`, `first`, `respond`, `respond_text`, `verify` |
| `std.web` | 6 | `StaticDir`, `StaticFile`, `StaticMount`, `WebParam`, `WebRoute`, `load_static` |

### そもそも標準に無いもの（U3 の範囲。ここでは直さない）

`String` への `+`（`OperandTypes`。連結は `concat`）、`Option.unwrap`（`NoSuchMember`）、`String.len`（文字数は `char_count`、バイト数は `byte_len`）。組み込み表にも埋め込み実装にも無いので、索引にも無い（あるように書かない）。U3-5 の再測定（[記録](../agent-benchmark/results/remeasure-2026-12-15-claude-sonnet-5-5.md)）でも、部品が入った状態で残る幻覚の名前（`Path.from`・`List.first`・`Option.unwrap`・`String.len` など）は、別名を足さない方針のまま。穴の順位と仕様判断は [標準ライブラリの穴の棚卸し](../stdlib-gaps-inventory.md)・[ADR 0102](../decisions/0102-stdlib-gaps-first-parts.md)。回避の書き方は [recipe.join-text](../recipes/join-text/recipe.md)・[recipe.stdin-sum](../recipes/stdin-sum/recipe.md)。

## 実装に結べない・内部表現だけの名前の一覧

利用側のシグネチャと効果は、組み込み表が正本（`surface[]` と同じ内容）。

### 組み込みで実装に結べないもの（66 件）

| 名前 | 利用側のシグネチャ | 効果 |
|---|---|---|
| `ct_eq` | `ct_eq(a: &Bytes, b: &Bytes) -> Bool` | none |
| `to_float` | `to_float(n: Int) -> Float` | none |
| `to_int` | `to_int(x: Float) -> Option<Int>` | none |
| `Bytes.from_list` | `from_list(bytes: &List<Int>) -> Result<Bytes, String>` | none |
| `Bytes.new` | `new() -> Bytes` | none |
| `Bytes.to_string_utf8` | `to_string_utf8(self: &Bytes) -> Result<String, String>` | none |
| `Bytes.with_capacity` | `with_capacity(capacity: Int) -> Bytes` | none |
| `Cell.new` | `new(value: T) -> Cell<T>` | none |
| `Float.from_bits` | `from_bits(n: Int) -> Float` | none |
| `Float.to_bits` | `to_bits(x: Float) -> Int` | none |
| `Int.ashr` | `ashr(self: Int, n: Int) -> Int` | none |
| `Int.min_value` | `min_value() -> Int` | none |
| `List.find` | `find(self: &List<T>, pred: fn(&T) -> Bool) -> Option<&T>` | of(pred) |
| `List.get_mut` | `get_mut(self: &mut List<T>, i: Int) -> Option<&mut T>` | none |
| `List.is_empty` | `is_empty(self: &List<T>) -> Bool` | none |
| `List.map` | `map<U>(self: &List<T>, f: fn(T) -> U) -> List<U>` | of(f) |
| `List.max` | `max(self: &List<T>) -> &T` | none |
| `List.max_by` | `max_by<K: Comparable>(self: &List<T>, key: fn(&T) -> K) -> Option<&T>` | of(key) |
| `List.min` | `min(self: &List<T>) -> &T` | none |
| `List.min_by` | `min_by<K: Comparable>(self: &List<T>, key: fn(&T) -> K) -> Option<&T>` | of(key) |
| `List.new` | `new() -> List<T>` | none |
| `List.sum` | `sum(self: &List<T>) -> T` | none |
| `Option.is_none` | `is_none(self: &Option<T>) -> Bool` | none |
| `Option.is_some` | `is_some(self: &Option<T>) -> Bool` | none |
| `Option.map` | `map<U>(self: Option<T>, f: fn(T) -> U) -> Option<U>` | of(f) |
| `Option.ok_or` | `ok_or<E>(self: Option<T>, error: E) -> Result<T, E>` | none |
| `Option.take` | `take(self: &mut Option<T>) -> Option<T>` | none |
| `Option.unwrap_or` | `unwrap_or(self: Option<T>, default: T) -> T` | none |
| `Path.as_bytes` | `as_bytes(self: &Path) -> Bytes` | none |
| `Path.is_empty` | `is_empty(self: &Path) -> Bool` | none |
| `Path.new` | `new(s: &String) -> Path` | none |
| `Result.is_err` | `is_err(self: &Result<T, E>) -> Bool` | none |
| `Result.is_ok` | `is_ok(self: &Result<T, E>) -> Bool` | none |
| `Result.map` | `map<U>(self: Result<T, E>, f: fn(T) -> U) -> Result<U, E>` | of(f) |
| `Result.map_err` | `map_err<F>(self: Result<T, E>, f: fn(E) -> F) -> Result<T, F>` | of(f) |
| `Result.ok` | `ok(self: Result<T, E>) -> Option<T>` | none |
| `Result.unwrap_or` | `unwrap_or(self: Result<T, E>, default: T) -> T` | none |
| `Shared.get` | `get(self: &Shared<Cell<T>>) -> T` | state |
| `Shared.new` | `new(value: T) -> Shared<T>` | none |
| `Shared.set` | `set(self: &Shared<Cell<T>>, value: T)` | state |
| `String.as_bytes` | `as_bytes(self: &String) -> Bytes` | none |
| `String.parse_float` | `parse_float(self: &String) -> Result<Float, ParseError>` | none |
| `env.args` | `args() -> List<String>` | env |
| `process.exit` | `exit(code: Int) -> Unit` | process |
| `Addr` | `型（型引数 0 個）` | なし |
| `Atomic` | `型（型引数 1 個）` | なし |
| `BinaryIoError` | `型（型引数 0 個）` | なし |
| `Bytes` | `型（型引数 0 個）` | なし |
| `Capacity` | `型（型引数 0 個）` | なし |
| `CapacityPermit` | `型（型引数 0 個）` | なし |
| `Cell` | `型（型引数 1 個）` | なし |
| `IoError` | `型（型引数 0 個）` | なし |
| `List` | `型（型引数 1 個）` | なし |
| `Lock` | `型（型引数 1 個）` | なし |
| `LockBroken` | `型（型引数 0 個）` | なし |
| `LockGuard` | `型（型引数 1 個）` | なし |
| `ParseError` | `型（型引数 0 個）` | なし |
| `Path` | `型（型引数 0 個）` | なし |
| `Receiver` | `型（型引数 1 個）` | なし |
| `RootGroup` | `型（型引数 0 個）` | なし |
| `RootSlot` | `型（型引数 0 個）` | なし |
| `Scope` | `型（型引数 0 個）` | なし |
| `Sender` | `型（型引数 1 個）` | なし |
| `Shared` | `型（型引数 1 個）` | なし |
| `SyncShared` | `型（型引数 1 個）` | なし |
| `TaskHandle` | `型（型引数 1 個）` | なし |

### 実装は内部表現（`Addr`）だけのもの（31 件）

| 名前 | 利用側のシグネチャ | 効果 |
|---|---|---|
| `Bytes.byte_len` | `byte_len(self: &Bytes) -> Int` | none |
| `Bytes.concat` | `concat(self: &Bytes, other: &Bytes) -> Bytes` | none |
| `Bytes.extend` | `extend(self: &mut Bytes, other: &Bytes)` | none |
| `Bytes.get` | `get(self: &Bytes, index: Int) -> Option<Int>` | none |
| `Bytes.is_empty` | `is_empty(self: &Bytes) -> Bool` | none |
| `Bytes.push` | `push(self: &mut Bytes, byte: Int)` | none |
| `Bytes.push_u16_be` | `push_u16_be(self: &mut Bytes, value: Int)` | none |
| `Bytes.push_u32_be` | `push_u32_be(self: &mut Bytes, value: Int)` | none |
| `Bytes.push_u32_le` | `push_u32_le(self: &mut Bytes, value: Int)` | none |
| `Bytes.push_u64_be` | `push_u64_be(self: &mut Bytes, value: Int)` | none |
| `Bytes.read_u32_be` | `read_u32_be(self: &Bytes, offset: Int) -> Option<Int>` | none |
| `Bytes.set` | `set(self: &mut Bytes, index: Int, byte: Int) -> Result<Unit, String>` | none |
| `Bytes.slice` | `slice(self: &Bytes, start: Int, end: Int) -> Result<Bytes, String>` | none |
| `List.get` | `get(self: &List<T>, i: Int) -> Option<&T>` | none |
| `List.len` | `len(self: &List<T>) -> Int` | none |
| `List.push` | `push(self: &mut List<T>, x: T)` | none |
| `Path.file_name` | `file_name(self: &Path) -> Option<String>` | none |
| `Path.join` | `join(self: &Path, name: &String) -> Path` | none |
| `Path.parent` | `parent(self: &Path) -> Option<Path>` | none |
| `String.byte_len` | `byte_len(self: &String) -> Int` | none |
| `String.char_count` | `char_count(self: &String) -> Int` | none |
| `String.is_empty` | `is_empty(self: &String) -> Bool` | none |
| `String.lines` | `lines(self: &String) -> List<String>` | none |
| `String.parse_int` | `parse_int(self: &String) -> Result<Int, ParseError>` | none |
| `String.trim` | `trim(self: &String) -> String` | none |
| `console.log` | `log<T: Displayable>(x: &T)` | console |
| `env.get` | `get(name: &String) -> Option<String>` | env |
| `fs.read` | `read(p: &Path) -> Result<String, IoError>` | fs.read |
| `fs.read_bytes` | `read_bytes(p: &Path, max: Int) -> Result<Bytes, BinaryIoError>` | fs.read |
| `fs.write` | `write(p: &Path, s: &String) -> Result<Unit, IoError>` | fs.write |
| `fs.write_bytes` | `write_bytes(p: &Path, data: &Bytes, max: Int) -> Result<Unit, BinaryIoError>` | fs.write |
