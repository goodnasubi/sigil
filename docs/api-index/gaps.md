# 索引の欠け（生成物）

**このファイルは `python3 scripts/api-index.py gen` が、[surface-names.tsv](surface-names.tsv)（処理系の組み込み表から出した、利用側が書く名前）と [std-index.json](std-index.json)（`sigil spec --std --json` の生成物）から作る。手で直さない。**意味と読み方は [README.md](README.md)。

利用側が書く名前 459 件のうち、索引に利用側の型で載るもの 363 件、**内部表現（`Addr`）でしか載らないもの 31 件、索引に全く無いもの 65 件**。

「載る」は、同じ名前の公開項目があること（`ns.fn` は同じ名前空間の関数、`型.メソッド` は同名のメソッド、`String`・`Int`・`List`・`Bytes`・`Path`・`Float` は対応する `std.core.*` の同名の関数）。シグネチャの一致までは見ない。

## 索引に全く無いもの（65 件）

`spec --std` に現れない。利用側のシグネチャと効果は、下の表（処理系の組み込み表）が正本。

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
| `env.args` | `args() -> List<String>` | env |
| `process.exit` | `exit(code: Int) -> Unit` | process |
| `Addr` | `Addr（型引数 0 個）` | なし |
| `Atomic` | `Atomic（型引数 1 個）` | なし |
| `BinaryIoError` | `BinaryIoError（型引数 0 個）` | なし |
| `Bytes` | `Bytes（型引数 0 個）` | なし |
| `Capacity` | `Capacity（型引数 0 個）` | なし |
| `CapacityPermit` | `CapacityPermit（型引数 0 個）` | なし |
| `Cell` | `Cell（型引数 1 個）` | なし |
| `IoError` | `IoError（型引数 0 個）` | なし |
| `List` | `List（型引数 1 個）` | なし |
| `Lock` | `Lock（型引数 1 個）` | なし |
| `LockBroken` | `LockBroken（型引数 0 個）` | なし |
| `LockGuard` | `LockGuard（型引数 1 個）` | なし |
| `ParseError` | `ParseError（型引数 0 個）` | なし |
| `Path` | `Path（型引数 0 個）` | なし |
| `Receiver` | `Receiver（型引数 1 個）` | なし |
| `RootGroup` | `RootGroup（型引数 0 個）` | なし |
| `RootSlot` | `RootSlot（型引数 0 個）` | なし |
| `Scope` | `Scope（型引数 0 個）` | なし |
| `Sender` | `Sender（型引数 1 個）` | なし |
| `Shared` | `Shared（型引数 1 個）` | なし |
| `SyncShared` | `SyncShared（型引数 1 個）` | なし |
| `TaskHandle` | `TaskHandle（型引数 1 個）` | なし |

## 内部表現（`Addr`）でしか載らないもの（31 件）

`spec --std` には載るが、引数・戻り値が `Addr` で、利用側が書く型ではない。利用側のシグネチャは下の表が正本。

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
