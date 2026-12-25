# 標準ライブラリ API 索引（生成物）

**このファイルは `python3 scripts/api-index.py gen` が組み込み表（`src/stdlib.rs`）と `sigil spec --std --json` から生成する。手で直さない**（古くなると試験 `tests/api_index_1260.rs` が落ちる）。読み方・限界は [README.md](README.md)。

`internal` が `Addr` の行は、埋め込み実装の内部表現（`Addr`）で書かれたシグネチャで、利用側の書き方ではない。

公開の項目数: 593

## 利用側が書く名前（500 件。シグネチャ・効果の正本は組み込み表 `src/stdlib.rs`）

利用側が書く型・効果で引く表。`実装` は対応する埋め込み実装の有無（`Addr` は実装が内部表現だけ、`-` は処理系の内蔵）。

| 名前 | シグネチャ | 効果 | 実装 |
|---|---|---|---|
| `aes128_gcm_open` | `aes128_gcm_open(key: &Aes128GcmKey, nonce: &Nonce96, aad: &Bytes, sealed: &Bytes) -> Result<Secret, AeadError>` | none | あり |
| `aes128_gcm_seal` | `aes128_gcm_seal(key: &Aes128GcmKey, nonce: Nonce96, aad: &Bytes, plaintext: &Secret) -> Result<Bytes, AeadError>` | none | あり |
| `aes256_gcm_open` | `aes256_gcm_open(key: &Aes256GcmKey, nonce: &Nonce96, aad: &Bytes, sealed: &Bytes) -> Result<Secret, AeadError>` | none | あり |
| `aes256_gcm_seal` | `aes256_gcm_seal(key: &Aes256GcmKey, nonce: Nonce96, aad: &Bytes, plaintext: &Secret) -> Result<Bytes, AeadError>` | none | あり |
| `chacha20_poly1305_open` | `chacha20_poly1305_open(key: &ChaCha20Poly1305Key, nonce: &Nonce96, aad: &Bytes, sealed: &Bytes) -> Result<Secret, AeadError>` | none | あり |
| `chacha20_poly1305_seal` | `chacha20_poly1305_seal(key: &ChaCha20Poly1305Key, nonce: Nonce96, aad: &Bytes, plaintext: &Secret) -> Result<Bytes, AeadError>` | none | あり |
| `ct_eq` | `ct_eq(a: &Bytes, b: &Bytes) -> Bool` | none | - |
| `ecdh_p256_public_key` | `ecdh_p256_public_key(private: &EcdhP256PrivateKey) -> EcdhP256PublicKey` | none | あり |
| `ecdh_p256_shared_secret` | `ecdh_p256_shared_secret(private: &EcdhP256PrivateKey, peer: &EcdhP256PublicKey) -> Secret` | none | あり |
| `ecdsa_p256_public_key` | `ecdsa_p256_public_key(private: &EcdsaP256PrivateKey) -> EcdsaP256PublicKey` | none | あり |
| `ecdsa_p256_sign` | `ecdsa_p256_sign(private: &EcdsaP256PrivateKey, message: &Bytes) -> Result<EcdsaP256Signature, EcdsaP256Error>` | none | あり |
| `ecdsa_p256_verify` | `ecdsa_p256_verify(public: &EcdsaP256PublicKey, message: &Bytes, signature: &EcdsaP256Signature) -> Bool` | none | あり |
| `hkdf_expand_sha256` | `hkdf_expand_sha256(prk: &HkdfSha256Prk, info: &Bytes, out_len: Int) -> Secret` | none | あり |
| `hkdf_expand_sha384` | `hkdf_expand_sha384(prk: &HkdfSha384Prk, info: &Bytes, out_len: Int) -> Secret` | none | あり |
| `hkdf_extract_sha256` | `hkdf_extract_sha256(salt: Option<Secret>, ikm: &Secret) -> HkdfSha256Prk` | none | あり |
| `hkdf_extract_sha384` | `hkdf_extract_sha384(salt: Option<Secret>, ikm: &Secret) -> HkdfSha384Prk` | none | あり |
| `hmac_sha256` | `hmac_sha256(key: &Secret, message: &Bytes) -> Secret` | none | あり |
| `pbkdf2_sha256` | `pbkdf2_sha256(password: &Secret, salt: &Bytes, iterations: Int, dk_len: Int) -> Secret` | task.suspend | あり |
| `sha256` | `sha256(data: &Bytes) -> Bytes` | none | あり |
| `sha384` | `sha384(data: &Bytes) -> Bytes` | none | あり |
| `to_float` | `to_float(n: Int) -> Float` | none | - |
| `to_int` | `to_int(x: Float) -> Option<Int>` | none | - |
| `verify_hmac_sha256` | `verify_hmac_sha256(key: &Secret, message: &Bytes, expected: &Bytes) -> Bool` | none | あり |
| `x25519_public_key` | `x25519_public_key(private: &X25519PrivateKey) -> X25519PublicKey` | none | あり |
| `x25519_shared_secret` | `x25519_shared_secret(private: &X25519PrivateKey, peer: &X25519PublicKey) -> Result<Secret, X25519Error>` | none | あり |
| `Aes128GcmKey.from_secret` | `from_secret(key: Secret) -> Result<Aes128GcmKey, AeadError>` | none | あり |
| `Aes256GcmKey.from_secret` | `from_secret(key: Secret) -> Result<Aes256GcmKey, AeadError>` | none | あり |
| `AppConfig.app_limits` | `app_limits(self: &AppConfig) -> AppLimits` | none | あり |
| `AppConfig.host` | `host(self: &AppConfig) -> String` | none | あり |
| `AppConfig.http_limits` | `http_limits(self: &AppConfig) -> HttpLimits` | none | あり |
| `AppConfig.log_memory_bound` | `log_memory_bound(self: &AppConfig)` | console | あり |
| `AppConfig.port` | `port(self: &AppConfig) -> Int` | none | あり |
| `AppLimits.json_max_depth` | `json_max_depth(self: &AppLimits) -> Int` | none | あり |
| `AppLimits.query_params_max` | `query_params_max(self: &AppLimits) -> Int` | none | あり |
| `AppLimits.shutdown_grace_ms` | `shutdown_grace_ms(self: &AppLimits) -> Int` | none | あり |
| `AppRequest.body` | `body(self: &AppRequest) -> Bytes` | none | あり |
| `AppRequest.header` | `header(self: &AppRequest, name: &String) -> Option<Bytes>` | none | あり |
| `AppRequest.header_count` | `header_count(self: &AppRequest, name: &String) -> Int` | none | あり |
| `AppRequest.identity` | `identity(self: &AppRequest) -> Option<AuthIdentity>` | none | あり |
| `AppRequest.json` | `json(self: &AppRequest) -> Result<JsonValue, HttpResponse>` | none | あり |
| `AppRequest.json_int` | `json_int(self: &AppRequest, name: &String) -> Result<Int, HttpResponse>` | none | あり |
| `AppRequest.json_string` | `json_string(self: &AppRequest, name: &String) -> Result<String, HttpResponse>` | none | あり |
| `AppRequest.method` | `method(self: &AppRequest) -> String` | none | あり |
| `AppRequest.param` | `param(self: &AppRequest, name: &String) -> Result<String, HttpResponse>` | none | あり |
| `AppRequest.param_int` | `param_int(self: &AppRequest, name: &String) -> Result<Int, HttpResponse>` | none | あり |
| `AppRequest.path` | `path(self: &AppRequest) -> String` | none | あり |
| `AppRequest.query` | `query(self: &AppRequest, name: &String) -> Result<String, HttpResponse>` | none | あり |
| `AppRequest.query_int` | `query_int(self: &AppRequest, name: &String) -> Result<Int, HttpResponse>` | none | あり |
| `AuthIdentity.new` | `new(subject: String) -> AuthIdentity` | none | あり |
| `AuthIdentity.subject` | `subject(self: &AuthIdentity) -> String` | none | あり |
| `BearerConfig.into_verifier` | `into_verifier(self: BearerConfig) -> Result<AuthVerifier, ConfigError>` | clock | あり |
| `Bytes.byte_len` | `byte_len(self: &Bytes) -> Int` | none | Addr |
| `Bytes.concat` | `concat(self: &Bytes, other: &Bytes) -> Bytes` | none | Addr |
| `Bytes.extend` | `extend(self: &mut Bytes, other: &Bytes)` | none | Addr |
| `Bytes.from_list` | `from_list(bytes: &List<Int>) -> Result<Bytes, String>` | none | - |
| `Bytes.get` | `get(self: &Bytes, index: Int) -> Option<Int>` | none | Addr |
| `Bytes.is_empty` | `is_empty(self: &Bytes) -> Bool` | none | Addr |
| `Bytes.new` | `new() -> Bytes` | none | - |
| `Bytes.push` | `push(self: &mut Bytes, byte: Int)` | none | Addr |
| `Bytes.push_u16_be` | `push_u16_be(self: &mut Bytes, value: Int)` | none | Addr |
| `Bytes.push_u32_be` | `push_u32_be(self: &mut Bytes, value: Int)` | none | Addr |
| `Bytes.push_u32_le` | `push_u32_le(self: &mut Bytes, value: Int)` | none | Addr |
| `Bytes.push_u64_be` | `push_u64_be(self: &mut Bytes, value: Int)` | none | Addr |
| `Bytes.read_u32_be` | `read_u32_be(self: &Bytes, offset: Int) -> Option<Int>` | none | Addr |
| `Bytes.set` | `set(self: &mut Bytes, index: Int, byte: Int) -> Result<Unit, String>` | none | Addr |
| `Bytes.slice` | `slice(self: &Bytes, start: Int, end: Int) -> Result<Bytes, String>` | none | Addr |
| `Bytes.to_string_utf8` | `to_string_utf8(self: &Bytes) -> Result<String, String>` | none | - |
| `Bytes.with_capacity` | `with_capacity(capacity: Int) -> Bytes` | none | - |
| `Cell.new` | `new(value: T) -> Cell<T>` | none | - |
| `ChaCha20Poly1305Key.from_secret` | `from_secret(key: Secret) -> Result<ChaCha20Poly1305Key, AeadError>` | none | あり |
| `ConfigError.kind` | `kind(self: &ConfigError) -> String` | none | あり |
| `ConfigError.name` | `name(self: &ConfigError) -> String` | none | あり |
| `Dir.close` | `close(self: Dir) -> Result<Unit, IoError>` | fs | あり |
| `Dir.create_file` | `create_file(self: &Dir, subpath: &Path) -> Result<File, IoError>` | fs | あり |
| `Dir.file_mode` | `file_mode(self: &Dir, subpath: &Path) -> Result<Int, IoError>` | fs | あり |
| `Dir.open` | `open(p: &Path) -> Result<Dir, IoError>` | fs | あり |
| `Dir.open_file` | `open_file(self: &Dir, subpath: &Path, options: &OpenOptions) -> Result<File, IoError>` | fs | あり |
| `Dir.read_entries` | `read_entries(self: &Dir, max_entries: Int) -> Result<List<DirEntry>, IoError>` | fs | あり |
| `Dir.read_link` | `read_link(self: &Dir, subpath: &Path, max_len: Int) -> Result<Bytes, IoError>` | fs | あり |
| `Dir.remove_file` | `remove_file(self: &Dir, subpath: &Path) -> Result<Unit, IoError>` | fs | あり |
| `Dir.set_file_mode` | `set_file_mode(self: &Dir, subpath: &Path, mode: Int) -> Result<Unit, IoError>` | fs | あり |
| `Dir.sync` | `sync(self: &Dir) -> Result<Unit, IoError>` | fs | あり |
| `DirEntry.is_dir` | `is_dir(self: &DirEntry) -> Bool` | none | あり |
| `DirEntry.is_file` | `is_file(self: &DirEntry) -> Bool` | none | あり |
| `DirEntry.is_symlink` | `is_symlink(self: &DirEntry) -> Bool` | none | あり |
| `DirEntry.name` | `name(self: &DirEntry) -> String` | none | あり |
| `EcdhP256PrivateKey.from_secret` | `from_secret(key: Secret) -> Result<EcdhP256PrivateKey, EcdhP256Error>` | none | あり |
| `EcdhP256PublicKey.from_bytes` | `from_bytes(encoded: &Bytes) -> Result<EcdhP256PublicKey, EcdhP256Error>` | none | あり |
| `EcdhP256PublicKey.to_bytes` | `to_bytes(self: &EcdhP256PublicKey) -> Bytes` | none | あり |
| `EcdsaP256PrivateKey.from_secret` | `from_secret(key: Secret) -> Result<EcdsaP256PrivateKey, EcdsaP256Error>` | none | あり |
| `EcdsaP256PublicKey.from_bytes` | `from_bytes(encoded: &Bytes) -> Result<EcdsaP256PublicKey, EcdsaP256Error>` | none | あり |
| `EcdsaP256PublicKey.to_bytes` | `to_bytes(self: &EcdsaP256PublicKey) -> Bytes` | none | あり |
| `EcdsaP256Signature.from_der` | `from_der(encoded: &Bytes) -> Result<EcdsaP256Signature, EcdsaP256Error>` | none | あり |
| `EcdsaP256Signature.to_der` | `to_der(self: &EcdsaP256Signature) -> Bytes` | none | あり |
| `File.byte_len` | `byte_len(self: &File) -> Result<Int, IoError>` | fs | あり |
| `File.close` | `close(self: File) -> Result<Unit, IoError>` | fs | あり |
| `File.mode` | `mode(self: &File) -> Result<Int, IoError>` | fs | あり |
| `File.mtime` | `mtime(self: &File) -> Result<Int, IoError>` | fs | あり |
| `File.read` | `read(self: &mut File, buf: &mut Bytes) -> Result<Int, IoError>` | fs | あり |
| `File.read_at` | `read_at(self: &File, buf: &mut Bytes, offset: Int) -> Result<Int, IoError>` | fs | あり |
| `File.read_exact_at` | `read_exact_at(self: &File, buf: &mut Bytes, offset: Int) -> Result<Unit, IoError>` | fs | あり |
| `File.set_mode` | `set_mode(self: &File, mode: Int) -> Result<Unit, IoError>` | fs | あり |
| `File.sync_all` | `sync_all(self: &File) -> Result<Unit, IoError>` | fs | あり |
| `File.sync_data` | `sync_data(self: &File) -> Result<Unit, IoError>` | fs | あり |
| `File.try_lock_exclusive` | `try_lock_exclusive(self: &File) -> Result<Bool, IoError>` | fs | あり |
| `File.try_lock_shared` | `try_lock_shared(self: &File) -> Result<Bool, IoError>` | fs | あり |
| `File.unlock` | `unlock(self: &File) -> Result<Unit, IoError>` | fs | あり |
| `File.write` | `write(self: &mut File, buf: &Bytes) -> Result<Int, IoError>` | fs | あり |
| `File.write_all` | `write_all(self: &mut File, buf: &Bytes) -> Result<Unit, IoError>` | fs | あり |
| `File.write_all_at` | `write_all_at(self: &File, buf: &Bytes, offset: Int) -> Result<Unit, IoError>` | fs | あり |
| `File.write_at` | `write_at(self: &File, buf: &Bytes, offset: Int) -> Result<Int, IoError>` | fs | あり |
| `Float.abs` | `abs(self: Float) -> Float` | none | あり |
| `Float.ceil` | `ceil(self: Float) -> Float` | none | あり |
| `Float.floor` | `floor(self: Float) -> Float` | none | あり |
| `Float.from_bits` | `from_bits(n: Int) -> Float` | none | - |
| `Float.max` | `max(self: Float, other: Float) -> Float` | none | あり |
| `Float.min` | `min(self: Float, other: Float) -> Float` | none | あり |
| `Float.round` | `round(self: Float) -> Float` | none | あり |
| `Float.to_bits` | `to_bits(x: Float) -> Int` | none | - |
| `Float.to_string` | `to_string(self: Float) -> String` | none | あり |
| `HttpError.status` | `status(self: &HttpError) -> Int` | none | あり |
| `HttpHeader.name` | `name(self: &HttpHeader) -> String` | none | あり |
| `HttpHeader.value` | `value(self: &HttpHeader) -> Bytes` | none | あり |
| `HttpLimits.backlog` | `backlog(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.body` | `body(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.body_ms` | `body_ms(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.chunk_line` | `chunk_line(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.conns` | `conns(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.encoded_body` | `encoded_body(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.handler_ms` | `handler_ms(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.head` | `head(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.head_ms` | `head_ms(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.headers` | `headers(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.idle_ms` | `idle_ms(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.memory_bound` | `memory_bound(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.request_line` | `request_line(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.requests` | `requests(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.response_body` | `response_body(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.send_ms` | `send_ms(self: &HttpLimits) -> Int` | none | あり |
| `HttpLimits.with_backlog` | `with_backlog(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_body` | `with_body(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_body_ms` | `with_body_ms(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_chunk_line` | `with_chunk_line(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_conns` | `with_conns(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_encoded_body` | `with_encoded_body(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_handler_ms` | `with_handler_ms(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_head` | `with_head(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_head_ms` | `with_head_ms(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_headers` | `with_headers(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_idle_ms` | `with_idle_ms(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_request_line` | `with_request_line(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_requests` | `with_requests(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_response_body` | `with_response_body(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpLimits.with_send_ms` | `with_send_ms(self: HttpLimits, v: Int) -> HttpLimits` | none | あり |
| `HttpParser.consumed` | `consumed(self: &HttpParser) -> Int` | none | あり |
| `HttpParser.feed` | `feed(self: &mut HttpParser, data: &Bytes, start: Int) -> Result<HttpProgress, HttpError>` | none | あり |
| `HttpParser.head` | `head(self: &HttpParser) -> Option<HttpRequestHead>` | none | あり |
| `HttpParser.held` | `held(self: &HttpParser) -> Int` | none | あり |
| `HttpParser.in_body` | `in_body(self: &HttpParser) -> Bool` | none | あり |
| `HttpParser.request_head` | `request_head(self: &HttpParser) -> Option<HttpRequestHead>` | none | あり |
| `HttpParser.wants_continue` | `wants_continue(self: &HttpParser) -> Bool` | none | あり |
| `HttpRequest.body` | `body(self: &HttpRequest) -> Bytes` | none | あり |
| `HttpRequest.body_len` | `body_len(self: &HttpRequest) -> Int` | none | あり |
| `HttpRequest.head` | `head(self: &HttpRequest) -> HttpRequestHead` | none | あり |
| `HttpRequest.header` | `header(self: &HttpRequest, name: &String) -> Option<Bytes>` | none | あり |
| `HttpRequest.headers` | `headers(self: &HttpRequest) -> List<HttpHeader>` | none | あり |
| `HttpRequest.method` | `method(self: &HttpRequest) -> String` | none | あり |
| `HttpRequest.path` | `path(self: &HttpRequest) -> Bytes` | none | あり |
| `HttpRequest.query` | `query(self: &HttpRequest) -> Bytes` | none | あり |
| `HttpRequest.request_head` | `request_head(self: &HttpRequest) -> HttpRequestHead` | none | あり |
| `HttpRequest.target` | `target(self: &HttpRequest) -> Bytes` | none | あり |
| `HttpRequest.version` | `version(self: &HttpRequest) -> Int` | none | あり |
| `HttpRequestHead.bytes` | `bytes(self: &HttpRequestHead) -> Bytes` | none | あり |
| `HttpRequestHead.header` | `header(self: &HttpRequestHead, name: &String) -> Option<Bytes>` | none | あり |
| `HttpRequestHead.headers` | `headers(self: &HttpRequestHead) -> List<HttpHeader>` | none | あり |
| `HttpRequestHead.method` | `method(self: &HttpRequestHead) -> String` | none | あり |
| `HttpRequestHead.path` | `path(self: &HttpRequestHead) -> Bytes` | none | あり |
| `HttpRequestHead.query` | `query(self: &HttpRequestHead) -> Bytes` | none | あり |
| `HttpRequestHead.target` | `target(self: &HttpRequestHead) -> Bytes` | none | あり |
| `HttpRequestHead.version` | `version(self: &HttpRequestHead) -> Int` | none | あり |
| `HttpResponse.body` | `body(self: &HttpResponse) -> Bytes` | none | あり |
| `HttpResponse.headers` | `headers(self: &HttpResponse) -> List<HttpHeader>` | none | あり |
| `HttpResponse.new` | `new(status: Int, body: Bytes) -> HttpResponse` | none | あり |
| `HttpResponse.status` | `status(self: &HttpResponse) -> Int` | none | あり |
| `HttpResponse.with_header` | `with_header(self: HttpResponse, name: &String, value: &Bytes) -> HttpResponse` | none | あり |
| `Int.ashr` | `ashr(self: Int, n: Int) -> Int` | none | - |
| `Int.min_value` | `min_value() -> Int` | none | - |
| `Int.rotl` | `rotl(self: Int, n: Int, width: Int) -> Int` | none | あり |
| `Int.rotr` | `rotr(self: Int, n: Int, width: Int) -> Int` | none | あり |
| `Int.rotr32` | `rotr32(self: Int, n: Int) -> Int` | none | あり |
| `Int.to_string` | `to_string(self: Int) -> String` | none | あり |
| `JsonField.index` | `index(self: &JsonField) -> Int` | none | あり |
| `JsonField.name` | `name(self: &JsonField) -> String` | none | あり |
| `JsonField.new` | `new(name: String, index: Int) -> JsonField` | none | あり |
| `JsonValue.new` | `new(nodes: List<JsonNode>, root: Int) -> JsonValue` | none | あり |
| `JsonValue.nodes` | `nodes(self: &JsonValue) -> List<JsonNode>` | none | あり |
| `JsonValue.root` | `root(self: &JsonValue) -> Int` | none | あり |
| `List.find` | `find(self: &List<T>, pred: fn(&T) -> Bool) -> Option<&T>` | of(pred) | - |
| `List.get` | `get(self: &List<T>, i: Int) -> Option<&T>` | none | Addr |
| `List.get_mut` | `get_mut(self: &mut List<T>, i: Int) -> Option<&mut T>` | none | - |
| `List.insert` | `insert(self: &mut List<T>, i: Int, x: T) -> Bool` | none | あり |
| `List.is_empty` | `is_empty(self: &List<T>) -> Bool` | none | - |
| `List.join` | `join(self: &List<String>, sep: &String) -> String` | none | あり |
| `List.len` | `len(self: &List<T>) -> Int` | none | Addr |
| `List.map` | `map<U>(self: &List<T>, f: fn(T) -> U) -> List<U>` | of(f) | - |
| `List.max` | `max(self: &List<T>) -> &T` | none | - |
| `List.max_by` | `max_by<K: Comparable>(self: &List<T>, key: fn(&T) -> K) -> Option<&T>` | of(key) | - |
| `List.min` | `min(self: &List<T>) -> &T` | none | - |
| `List.min_by` | `min_by<K: Comparable>(self: &List<T>, key: fn(&T) -> K) -> Option<&T>` | of(key) | - |
| `List.new` | `new() -> List<T>` | none | - |
| `List.push` | `push(self: &mut List<T>, x: T)` | none | Addr |
| `List.remove` | `remove(self: &mut List<T>, i: Int) -> Option<T>` | none | あり |
| `List.set` | `set(self: &mut List<T>, i: Int, x: T) -> Bool` | none | あり |
| `List.sort` | `sort(self: &mut List<Int>)` | none | あり |
| `List.sum` | `sum(self: &List<T>) -> T` | none | - |
| `Map.contains_key` | `contains_key(self: &Map<V>, key: &String) -> Bool` | none | あり |
| `Map.get` | `get(self: &Map<V>, key: &String) -> Option<V>` | none | あり |
| `Map.insert` | `insert(self: &mut Map<V>, key: String, value: V) -> Bool` | none | あり |
| `Map.is_empty` | `is_empty(self: &Map<V>) -> Bool` | none | あり |
| `Map.keys` | `keys(self: &Map<V>) -> List<String>` | none | あり |
| `Map.len` | `len(self: &Map<V>) -> Int` | none | あり |
| `Map.new` | `new() -> Map<V>` | none | あり |
| `Map.remove` | `remove(self: &mut Map<V>, key: &String) -> Option<V>` | none | あり |
| `Map.values` | `values(self: &Map<V>) -> List<V>` | none | あり |
| `Nonce96.from_slice` | `from_slice(b: &Bytes) -> Result<Nonce96, AeadError>` | none | あり |
| `OpenOptions.append` | `append(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `OpenOptions.create` | `create(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `OpenOptions.create_new` | `create_new(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `OpenOptions.follow_symlinks` | `follow_symlinks(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `OpenOptions.new` | `new() -> OpenOptions` | none | あり |
| `OpenOptions.open` | `open(self: &OpenOptions, p: &Path) -> Result<File, IoError>` | fs | あり |
| `OpenOptions.read` | `read(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `OpenOptions.truncate` | `truncate(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `OpenOptions.write` | `write(self: OpenOptions, val: Bool) -> OpenOptions` | none | あり |
| `Option.is_none` | `is_none(self: &Option<T>) -> Bool` | none | - |
| `Option.is_some` | `is_some(self: &Option<T>) -> Bool` | none | - |
| `Option.map` | `map<U>(self: Option<T>, f: fn(T) -> U) -> Option<U>` | of(f) | - |
| `Option.ok_or` | `ok_or<E>(self: Option<T>, error: E) -> Result<T, E>` | none | - |
| `Option.take` | `take(self: &mut Option<T>) -> Option<T>` | none | - |
| `Option.unwrap_or` | `unwrap_or(self: Option<T>, default: T) -> T` | none | - |
| `Path.as_bytes` | `as_bytes(self: &Path) -> Bytes` | none | - |
| `Path.file_name` | `file_name(self: &Path) -> Option<String>` | none | Addr |
| `Path.is_empty` | `is_empty(self: &Path) -> Bool` | none | - |
| `Path.join` | `join(self: &Path, name: &String) -> Path` | none | Addr |
| `Path.new` | `new(s: &String) -> Path` | none | - |
| `Path.parent` | `parent(self: &Path) -> Option<Path>` | none | Addr |
| `PgColumn.column_name` | `column_name(self: &PgColumn) -> String` | none | あり |
| `PgColumn.type_oid` | `type_oid(self: &PgColumn) -> Int` | none | あり |
| `PgConn.is_closed` | `is_closed(self: &PgConn) -> Bool` | none | あり |
| `PgConn.query` | `query(self: &mut PgConn, sql: &String, params: &List<PgParam>, limits: &PgQueryLimits) -> Result<PgResult, PgError>` | net.client, clock, task.spawn, task.suspend | あり |
| `PgConnectLimits.with_timeout` | `with_timeout(self: PgConnectLimits, ms: Int) -> Result<PgConnectLimits, PgError>` | none | あり |
| `PgLease.query` | `query(self: &mut PgLease, sql: &String, params: &List<PgParam>, limits: &PgQueryLimits) -> Result<PgResult, PgError>` | net.client, clock, task.spawn, task.suspend | あり |
| `PgLease.release` | `release(self: PgLease) -> Result<Bool, PgError>` | net.client, clock, task.spawn, task.share, task.suspend | あり |
| `PgPool.acquire` | `acquire(self: &PgPool) -> Result<PgLease, PgError>` | net.client, random, clock, task.spawn, task.share, task.suspend | あり |
| `PgPool.clone` | `clone(self: &PgPool) -> PgPool` | none | あり |
| `PgPoolLimits.max_result_wire` | `max_result_wire(self: &PgPoolLimits) -> Int` | none | あり |
| `PgPoolLimits.with_capacity` | `with_capacity(self: PgPoolLimits, connections: Int, waiters: Int) -> Result<PgPoolLimits, PgError>` | none | あり |
| `PgPoolLimits.with_timeouts` | `with_timeouts(self: PgPoolLimits, connect_ms: Int, query_ms: Int, cleanup_ms: Int, acquire_ms: Int) -> Result<PgPoolLimits, PgError>` | none | あり |
| `PgQueryLimits.with_result_bounds` | `with_result_bounds(self: PgQueryLimits, wire: Int, rows: Int) -> Result<PgQueryLimits, PgError>` | none | あり |
| `PgQueryLimits.with_timeout` | `with_timeout(self: PgQueryLimits, ms: Int) -> Result<PgQueryLimits, PgError>` | none | あり |
| `PgResult.column` | `column(self: &PgResult, index: Int) -> Option<&PgColumn>` | none | あり |
| `PgResult.columns` | `columns(self: &PgResult) -> Int` | none | あり |
| `PgResult.command` | `command(self: &PgResult) -> String` | none | あり |
| `PgResult.row` | `row(self: &PgResult, index: Int) -> Option<&List<Option<PgValue>>>` | none | あり |
| `PgResult.rows` | `rows(self: &PgResult) -> Int` | none | あり |
| `PgResult.status` | `status(self: &PgResult) -> Int` | none | あり |
| `Result.is_err` | `is_err(self: &Result<T, E>) -> Bool` | none | - |
| `Result.is_ok` | `is_ok(self: &Result<T, E>) -> Bool` | none | - |
| `Result.map` | `map<U>(self: Result<T, E>, f: fn(T) -> U) -> Result<U, E>` | of(f) | - |
| `Result.map_err` | `map_err<F>(self: Result<T, E>, f: fn(E) -> F) -> Result<T, F>` | of(f) | - |
| `Result.ok` | `ok(self: Result<T, E>) -> Option<T>` | none | - |
| `Result.unwrap_or` | `unwrap_or(self: Result<T, E>, default: T) -> T` | none | - |
| `Router.after` | `after(self: Router, hook: AfterHook) -> Router` | none | あり |
| `Router.before` | `before(self: Router, hook: BeforeHook) -> Router` | none | あり |
| `Router.dispatch` | `dispatch(self: &Router, req: &HttpRequest) -> HttpResponse` | db, console, clock, random, env, task.spawn, task.suspend, task.share | あり |
| `Router.needs_auth` | `needs_auth(self: &Router) -> Bool` | none | あり |
| `Router.new` | `new() -> Router` | none | あり |
| `Router.public_route` | `public_route(self: Router, method: String, path: String, handler: RouteHandler) -> Result<Router, HttpResponse>` | none | あり |
| `Router.public_routes` | `public_routes(self: &Router) -> List<String>` | none | あり |
| `Router.register` | `register(self: &mut Router, method: String, path: String, handler: RouteHandler, public: Bool) -> Unit` | none | あり |
| `Router.register_static` | `register_static(self: &mut Router, url_prefix: String, fs_path: String) -> Unit` | none | あり |
| `Router.route` | `route(self: Router, method: String, path: String, handler: RouteHandler) -> Result<Router, HttpResponse>` | none | あり |
| `Router.with_auth` | `with_auth(self: Router, verifier: AuthVerifier) -> Router` | none | あり |
| `Router.with_limits` | `with_limits(self: Router, limits: &AppLimits) -> Router` | none | あり |
| `Secret.byte_len` | `byte_len(self: &Secret) -> Int` | none | あり |
| `Secret.expose` | `expose(self: &Secret) -> Bytes` | none | あり |
| `Secret.from_bytes` | `from_bytes(b: Bytes) -> Secret` | none | あり |
| `Set.add` | `add(self: &mut Set, item: String) -> Bool` | none | あり |
| `Set.contains` | `contains(self: &Set, item: &String) -> Bool` | none | あり |
| `Set.is_empty` | `is_empty(self: &Set) -> Bool` | none | あり |
| `Set.len` | `len(self: &Set) -> Int` | none | あり |
| `Set.new` | `new() -> Set` | none | あり |
| `Set.remove` | `remove(self: &mut Set, item: &String) -> Bool` | none | あり |
| `Set.to_list` | `to_list(self: &Set) -> List<String>` | none | あり |
| `Sha256.finalize` | `finalize(self: &mut Sha256) -> Bytes` | none | あり |
| `Sha256.new` | `new() -> Sha256` | none | あり |
| `Sha256.update` | `update(self: &mut Sha256, data: &Bytes)` | none | あり |
| `Sha384.finalize` | `finalize(self: &mut Sha384) -> Bytes` | none | あり |
| `Sha384.new` | `new() -> Sha384` | none | あり |
| `Sha384.update` | `update(self: &mut Sha384, data: &Bytes)` | none | あり |
| `Shared.get` | `get(self: &Shared<Cell<T>>) -> T` | state | - |
| `Shared.new` | `new(value: T) -> Shared<T>` | none | - |
| `Shared.set` | `set(self: &Shared<Cell<T>>, value: T)` | state | - |
| `ShutdownSignal.wait` | `wait(self: &ShutdownSignal) -> Result<Unit, NetError>` | net.server, task.suspend | あり |
| `String.as_bytes` | `as_bytes(self: &String) -> Bytes` | none | - |
| `String.byte_len` | `byte_len(self: &String) -> Int` | none | Addr |
| `String.char_count` | `char_count(self: &String) -> Int` | none | Addr |
| `String.concat` | `concat(self: &String, other: &String) -> String` | none | あり |
| `String.contains` | `contains(self: &String, pat: &String) -> Bool` | none | あり |
| `String.ends_with` | `ends_with(self: &String, suffix: &String) -> Bool` | none | あり |
| `String.is_empty` | `is_empty(self: &String) -> Bool` | none | Addr |
| `String.lines` | `lines(self: &String) -> List<String>` | none | Addr |
| `String.parse_float` | `parse_float(self: &String) -> Result<Float, ParseError>` | none | - |
| `String.parse_int` | `parse_int(self: &String) -> Result<Int, ParseError>` | none | Addr |
| `String.replace` | `replace(self: &String, from: &String, to: &String) -> String` | none | あり |
| `String.split` | `split(self: &String, sep: &String) -> List<String>` | none | あり |
| `String.starts_with` | `starts_with(self: &String, prefix: &String) -> Bool` | none | あり |
| `String.substring` | `substring(self: &String, start: Int, end: Int) -> Result<String, String>` | none | あり |
| `String.to_lower` | `to_lower(self: &String) -> String` | none | あり |
| `String.to_upper` | `to_upper(self: &String) -> String` | none | あり |
| `String.trim` | `trim(self: &String) -> String` | none | Addr |
| `TcpClient.read` | `read(self: &mut TcpClient, max: Int) -> Result<Bytes, NetError>` | net.client, task.suspend | あり |
| `TcpClient.write_all` | `write_all(self: &mut TcpClient, data: &Bytes) -> Result<Unit, NetError>` | net.client, task.suspend | あり |
| `TcpListener.accept` | `accept(self: &TcpListener) -> Result<TcpStream, NetError>` | net.server, task.suspend | あり |
| `TcpListener.local_port` | `local_port(self: &TcpListener) -> Int` | net.server | あり |
| `TcpStream.local_addr` | `local_addr(self: &TcpStream) -> Result<(String, Int), NetError>` | net.server | あり |
| `TcpStream.peer_addr` | `peer_addr(self: &TcpStream) -> Result<(String, Int), NetError>` | net.server | あり |
| `TcpStream.read` | `read(self: &TcpStream, max: Int) -> Result<Bytes, NetError>` | net.server, task.suspend | あり |
| `TcpStream.shutdown` | `shutdown(self: &TcpStream) -> Result<Unit, NetError>` | net.server | あり |
| `TcpStream.write_all` | `write_all(self: &TcpStream, data: &Bytes) -> Result<Unit, NetError>` | net.server, task.suspend | あり |
| `UdpClient.local_port` | `local_port(self: &UdpClient) -> Int` | net.client | あり |
| `UdpClient.recv_from` | `recv_from(self: &mut UdpClient, max: Int) -> Result<(Bytes, String, Int), UdpReceiveError>` | net.client, task.suspend | あり |
| `UdpClient.send_to` | `send_to(self: &mut UdpClient, data: &Bytes, host: &String, port: Int) -> Result<Unit, NetError>` | net.client, task.suspend | あり |
| `UdpSocket.local_port` | `local_port(self: &UdpSocket) -> Int` | net.server | あり |
| `UdpSocket.recv_from` | `recv_from(self: &mut UdpSocket, max: Int) -> Result<(Bytes, String, Int), UdpReceiveError>` | net.server, task.suspend | あり |
| `UdpSocket.send_to` | `send_to(self: &mut UdpSocket, data: &Bytes, host: &String, port: Int) -> Result<Unit, NetError>` | net.server, task.suspend | あり |
| `X25519Error.is_all_zero_shared_secret` | `is_all_zero_shared_secret(self: &X25519Error) -> Bool` | none | あり |
| `X25519Error.is_invalid_key_length` | `is_invalid_key_length(self: &X25519Error) -> Bool` | none | あり |
| `X25519PrivateKey.from_secret` | `from_secret(key: Secret) -> Result<X25519PrivateKey, X25519Error>` | none | あり |
| `X25519PublicKey.as_bytes` | `as_bytes(self: &X25519PublicKey) -> Bytes` | none | あり |
| `X25519PublicKey.from_bytes` | `from_bytes(bytes: Bytes) -> Result<X25519PublicKey, X25519Error>` | none | あり |
| `clock.monotonic_nanos` | `monotonic_nanos() -> Option<Int>` | clock | あり |
| `clock.monotonic_resolution_nanos` | `monotonic_resolution_nanos() -> Option<Int>` | clock | あり |
| `clock.realtime_resolution_nanos` | `realtime_resolution_nanos() -> Option<Int>` | clock | あり |
| `clock.slew_realtime` | `slew_realtime(rate_ppb: Int) -> Result<ClockSlewStatus, ClockAdjustError>` | clock_adjust | あり |
| `clock.step_realtime` | `step_realtime(unix_sec: Int, nsec: Int) -> Result<Unit, ClockAdjustError>` | clock_adjust | あり |
| `clock.unix_nanos` | `unix_nanos() -> Option<Int>` | clock | あり |
| `clock.unix_seconds` | `unix_seconds() -> Option<Int>` | clock | あり |
| `console.err` | `err(message: &String)` | console | あり |
| `console.log` | `log<T: Displayable>(x: &T)` | console | Addr |
| `console.read_line` | `read_line() -> Option<String>` | console | あり |
| `env.args` | `args() -> List<String>` | env | - |
| `env.get` | `get(name: &String) -> Option<String>` | env | Addr |
| `fs.create_dir` | `create_dir(p: &Path) -> Result<Unit, IoError>` | fs | あり |
| `fs.create_dir_all` | `create_dir_all(p: &Path) -> Result<Unit, IoError>` | fs | あり |
| `fs.open_dir` | `open_dir(p: &Path) -> Result<Dir, IoError>` | fs | あり |
| `fs.open_options` | `open_options() -> OpenOptions` | none | あり |
| `fs.read` | `read(p: &Path) -> Result<String, IoError>` | fs.read | Addr |
| `fs.read_bytes` | `read_bytes(p: &Path, max: Int) -> Result<Bytes, BinaryIoError>` | fs.read | Addr |
| `fs.remove_dir` | `remove_dir(p: &Path) -> Result<Unit, IoError>` | fs | あり |
| `fs.remove_file` | `remove_file(p: &Path) -> Result<Unit, IoError>` | fs | あり |
| `fs.rename` | `rename(from: &Path, to: &Path) -> Result<Unit, IoError>` | fs | あり |
| `fs.write` | `write(p: &Path, s: &String) -> Result<Unit, IoError>` | fs.write | Addr |
| `fs.write_bytes` | `write_bytes(p: &Path, data: &Bytes, max: Int) -> Result<Unit, BinaryIoError>` | fs.write | Addr |
| `http.abort_conn` | `abort_conn(c: HttpConn, limits: &HttpLimits) -> Unit` | net.server, clock, task.spawn, task.suspend, task.share | あり |
| `http.conn` | `conn(s: TcpStream) -> HttpConn` | none | あり |
| `http.default_limits` | `default_limits() -> HttpLimits` | none | あり |
| `http.parser` | `parser(limits: &HttpLimits) -> HttpParser` | none | あり |
| `http.serve_conn` | `serve_conn(c: &HttpConn, limits: &HttpLimits, h: fn(&HttpRequest) -> HttpResponse) -> Unit` | net.server, clock, task.spawn, task.suspend, task.share, of(h) | あり |
| `json.parse` | `parse(data: &Bytes) -> Result<JsonValue, Int>` | none | あり |
| `json.stringify` | `stringify(value: &JsonValue) -> Result<Bytes, Int>` | none | あり |
| `net.connect` | `connect(host: &String, port: Int) -> Result<TcpClient, NetError>` | net.client, task.suspend | あり |
| `net.listen` | `listen(host: &String, port: Int, backlog: Int) -> Result<TcpListener, NetError>` | net.server | あり |
| `net.shutdown_signal` | `shutdown_signal() -> Result<ShutdownSignal, NetError>` | net.server | あり |
| `net.udp_bind` | `udp_bind(host: &String, port: Int) -> Result<UdpSocket, NetError>` | net.server | あり |
| `net.udp_open` | `udp_open() -> Result<UdpClient, NetError>` | net.client | あり |
| `pg.config` | `config(host: String, port: Int, user: String, database: String, password: Secret) -> Result<PgConfig, PgError>` | none | あり |
| `pg.connect` | `connect(config: PgConfig, limits: &PgConnectLimits) -> Result<PgConn, PgError>` | net.client, random, clock, task.spawn, task.suspend | あり |
| `pg.default_connect_limits` | `default_connect_limits() -> PgConnectLimits` | none | あり |
| `pg.default_pool_limits` | `default_pool_limits() -> PgPoolLimits` | none | あり |
| `pg.default_query_limits` | `default_query_limits() -> PgQueryLimits` | none | あり |
| `pg.param` | `param(oid: Int, value: Option<PgValue>) -> Result<PgParam, PgError>` | none | あり |
| `pg.pool` | `pool(config: PgConfig, limits: &PgPoolLimits) -> Result<PgPool, PgError>` | none | あり |
| `process.exit` | `exit(code: Int) -> Unit` | process | - |
| `process.run` | `run(program: &String, args: &List<String>, opts: &RunOptions) -> Result<ProcessOutput, ProcessError>` | process | あり |
| `random.bytes` | `bytes(len: Int) -> Option<Bytes>` | random | あり |
| `web.app_error_response` | `app_error_response(e: AppError) -> HttpResponse` | none | あり |
| `web.error_response` | `error_response(status: Int) -> HttpResponse` | none | あり |
| `web.json_find` | `json_find(fields: &List<JsonField>, name: &String) -> Option<Int>` | none | あり |
| `web.json_input` | `json_input(req: &AppRequest, limit: Int) -> Result<JsonValue, HttpResponse>` | none | あり |
| `web.json_int_ok` | `json_int_ok(value: Int) -> Bool` | none | あり |
| `web.json_int_text` | `json_int_text(value: Int) -> Option<Bytes>` | none | あり |
| `web.json_output` | `json_output(body: Bytes) -> HttpResponse` | none | あり |
| `web.json_quote` | `json_quote(text: &String) -> Bytes` | none | あり |
| `web.load_bearer_config` | `load_bearer_config() -> Result<BearerConfig, ConfigError>` | env | あり |
| `web.load_config` | `load_config() -> Result<AppConfig, ConfigError>` | env | あり |
| `web.serve` | `serve(router: Router, port: Int) -> Result<Unit, ServerError>` | clock, console, env, fs, net.server, task.spawn, task.suspend | あり |
| `web.unit` | `unit() -> Unit` | none | あり |
| `web.validate` | `validate<T>(value: Option<T>) -> Result<T, HttpResponse>` | none | あり |
| `web.verify_bearer` | `verify_bearer(key: &Secret, audience: &String, token: &Bytes, now: Int) -> Result<AuthIdentity, String>` | none | あり |
| `Addr` | `型（型引数 0 個）` | なし | - |
| `AeadError` | `型（型引数 0 個）` | なし | あり |
| `Aes128GcmKey` | `型（型引数 0 個）` | なし | あり |
| `Aes256GcmKey` | `型（型引数 0 個）` | なし | あり |
| `AfterHook` | `型（型引数 0 個）` | なし | あり |
| `AppConfig` | `型（型引数 0 個）` | なし | あり |
| `AppError` | `型（型引数 0 個）` | なし | あり |
| `AppLimits` | `型（型引数 0 個）` | なし | あり |
| `AppRequest` | `型（型引数 0 個）` | なし | あり |
| `Atomic` | `型（型引数 1 個）` | なし | - |
| `AuthIdentity` | `型（型引数 0 個）` | なし | あり |
| `AuthPolicy` | `型（型引数 0 個）` | なし | あり |
| `AuthVerifier` | `型（型引数 0 個）` | なし | あり |
| `BearerConfig` | `型（型引数 0 個）` | なし | あり |
| `BeforeHook` | `型（型引数 0 個）` | なし | あり |
| `BinaryIoError` | `型（型引数 0 個）` | なし | - |
| `Bytes` | `型（型引数 0 個）` | なし | - |
| `Capacity` | `型（型引数 0 個）` | なし | - |
| `CapacityPermit` | `型（型引数 0 個）` | なし | - |
| `Cell` | `型（型引数 1 個）` | なし | - |
| `ChaCha20Poly1305Key` | `型（型引数 0 個）` | なし | あり |
| `ClockAdjustError` | `型（型引数 0 個）` | なし | あり |
| `ClockSlewStatus` | `型（型引数 0 個）` | なし | あり |
| `ConfigError` | `型（型引数 0 個）` | なし | あり |
| `Dir` | `型（型引数 0 個）` | なし | あり |
| `DirEntry` | `型（型引数 0 個）` | なし | あり |
| `EcdhP256Error` | `型（型引数 0 個）` | なし | あり |
| `EcdhP256PrivateKey` | `型（型引数 0 個）` | なし | あり |
| `EcdhP256PublicKey` | `型（型引数 0 個）` | なし | あり |
| `EcdsaP256Error` | `型（型引数 0 個）` | なし | あり |
| `EcdsaP256PrivateKey` | `型（型引数 0 個）` | なし | あり |
| `EcdsaP256PublicKey` | `型（型引数 0 個）` | なし | あり |
| `EcdsaP256Signature` | `型（型引数 0 個）` | なし | あり |
| `EnvPair` | `型（型引数 0 個）` | なし | あり |
| `File` | `型（型引数 0 個）` | なし | あり |
| `HkdfSha256Prk` | `型（型引数 0 個）` | なし | あり |
| `HkdfSha384Prk` | `型（型引数 0 個）` | なし | あり |
| `HttpConn` | `型（型引数 0 個）` | なし | あり |
| `HttpError` | `型（型引数 0 個）` | なし | あり |
| `HttpHeader` | `型（型引数 0 個）` | なし | あり |
| `HttpLimits` | `型（型引数 0 個）` | なし | あり |
| `HttpParser` | `型（型引数 0 個）` | なし | あり |
| `HttpProgress` | `型（型引数 0 個）` | なし | あり |
| `HttpRequest` | `型（型引数 0 個）` | なし | あり |
| `HttpRequestHead` | `型（型引数 0 個）` | なし | あり |
| `HttpResponse` | `型（型引数 0 個）` | なし | あり |
| `IoError` | `型（型引数 0 個）` | なし | - |
| `JsonField` | `型（型引数 0 個）` | なし | あり |
| `JsonNode` | `型（型引数 0 個）` | なし | あり |
| `JsonValue` | `型（型引数 0 個）` | なし | あり |
| `List` | `型（型引数 1 個）` | なし | - |
| `Lock` | `型（型引数 1 個）` | なし | - |
| `LockBroken` | `型（型引数 0 個）` | なし | - |
| `LockGuard` | `型（型引数 1 個）` | なし | - |
| `Map` | `型（型引数 1 個）` | なし | あり |
| `NetError` | `型（型引数 0 個）` | なし | あり |
| `Nonce96` | `型（型引数 0 個）` | なし | あり |
| `OpenOptions` | `型（型引数 0 個）` | なし | あり |
| `ParseError` | `型（型引数 0 個）` | なし | - |
| `Path` | `型（型引数 0 個）` | なし | - |
| `PgColumn` | `型（型引数 0 個）` | なし | あり |
| `PgConfig` | `型（型引数 0 個）` | なし | あり |
| `PgConn` | `型（型引数 0 個）` | なし | あり |
| `PgConnectLimits` | `型（型引数 0 個）` | なし | あり |
| `PgError` | `型（型引数 0 個）` | なし | あり |
| `PgLease` | `型（型引数 0 個）` | なし | あり |
| `PgParam` | `型（型引数 0 個）` | なし | あり |
| `PgPool` | `型（型引数 0 個）` | なし | あり |
| `PgPoolLimits` | `型（型引数 0 個）` | なし | あり |
| `PgQueryLimits` | `型（型引数 0 個）` | なし | あり |
| `PgResult` | `型（型引数 0 個）` | なし | あり |
| `PgValue` | `型（型引数 0 個）` | なし | あり |
| `ProcessError` | `型（型引数 0 個）` | なし | あり |
| `ProcessOutput` | `型（型引数 0 個）` | なし | あり |
| `Receiver` | `型（型引数 1 個）` | なし | - |
| `RootGroup` | `型（型引数 0 個）` | なし | - |
| `RootSlot` | `型（型引数 0 個）` | なし | - |
| `RouteHandler` | `型（型引数 0 個）` | なし | あり |
| `Router` | `型（型引数 0 個）` | なし | あり |
| `RunOptions` | `型（型引数 0 個）` | なし | あり |
| `Scope` | `型（型引数 0 個）` | なし | - |
| `Secret` | `型（型引数 0 個）` | なし | あり |
| `Sender` | `型（型引数 1 個）` | なし | - |
| `ServerError` | `型（型引数 0 個）` | なし | あり |
| `Set` | `型（型引数 0 個）` | なし | あり |
| `Sha256` | `型（型引数 0 個）` | なし | あり |
| `Sha384` | `型（型引数 0 個）` | なし | あり |
| `Shared` | `型（型引数 1 個）` | なし | - |
| `ShutdownSignal` | `型（型引数 0 個）` | なし | あり |
| `SyncShared` | `型（型引数 1 個）` | なし | - |
| `TaskHandle` | `型（型引数 1 個）` | なし | - |
| `TcpClient` | `型（型引数 0 個）` | なし | あり |
| `TcpListener` | `型（型引数 0 個）` | なし | あり |
| `TcpStream` | `型（型引数 0 個）` | なし | あり |
| `UdpClient` | `型（型引数 0 個）` | なし | あり |
| `UdpReceiveError` | `型（型引数 0 個）` | なし | あり |
| `UdpSocket` | `型（型引数 0 個）` | なし | あり |
| `X25519Error` | `型（型引数 0 個）` | なし | あり |
| `X25519PrivateKey` | `型（型引数 0 個）` | なし | あり |
| `X25519PublicKey` | `型（型引数 0 個）` | なし | あり |

## 埋め込み標準モジュールの実装（`sigil spec --std --json`）

### モジュール一覧

| モジュール | 公開の項目数 |
|---|---|
| [`std.core.bytes`](#stdcorebytes) | 23 |
| [`std.core.float_ops`](#stdcorefloat_ops) | 8 |
| [`std.core.int`](#stdcoreint) | 3 |
| [`std.core.int_text`](#stdcoreint_text) | 1 |
| [`std.core.list`](#stdcorelist) | 8 |
| [`std.core.list_ops`](#stdcorelist_ops) | 4 |
| [`std.core.map`](#stdcoremap) | 18 |
| [`std.core.path`](#stdcorepath) | 3 |
| [`std.core.string`](#stdcorestring) | 18 |
| [`std.core.string_text`](#stdcorestring_text) | 10 |
| [`std.crypto`](#stdcrypto) | 70 |
| [`std.http`](#stdhttp) | 47 |
| [`std.http.limits`](#stdhttplimits) | 33 |
| [`std.json`](#stdjson) | 11 |
| [`std.os.alloc`](#stdosalloc) | 4 |
| [`std.os.clock`](#stdosclock) | 10 |
| [`std.os.console`](#stdosconsole) | 3 |
| [`std.os.env`](#stdosenv) | 2 |
| [`std.os.fs`](#stdosfs) | 55 |
| [`std.os.io`](#stdosio) | 21 |
| [`std.os.net`](#stdosnet) | 30 |
| [`std.os.process`](#stdosprocess) | 5 |
| [`std.os.random`](#stdosrandom) | 1 |
| [`std.os.sched`](#stdossched) | 60 |
| [`std.os.thread`](#stdosthread) | 3 |
| [`std.pg`](#stdpg) | 60 |
| [`std.pg_scram`](#stdpg_scram) | 10 |
| [`std.web`](#stdweb) | 72 |

### std.core.bytes

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `byte_len(b: Addr) -> Int` | なし | Addr | バイト数を返す（定数時間）。バイト位置を要求する API にはこの値を使う |
| fn | `clone(b: Addr) -> Addr` | なし | Addr | 内容を写した新しい Bytes（cap = len）を返す |
| fn | `cmp(a: Addr, b: Addr) -> Int` | なし | Addr | バイト列の辞書順で比べる（-1・0・1。Rust の [u8]::cmp と同じ）。早く抜けてよい（秘密の値の比較には使わない） |
| fn | `concat(a: Addr, b: Addr) -> Addr` | なし | Addr | a の後に b を並べた新しい Bytes（cap = len）を返す |
| fn | `create(cap: Int) -> Addr` | なし | Addr | len = 0 で cap バイトの領域を持つ Bytes を作る。cap <= 0 は領域を確保しない |
| fn | `ct_equal(a: Addr, b: Addr) -> Bool` | なし | Addr | 同じ長さで全バイトが等しいか。長さが違えば偽。同じ長さなら途中で抜けず、全バイトの x ^ y を \| で積んで最後に 0 と比べる（秘密の値に依存する分岐・添字がない。ADR 0023 決定 4 の 2） |
| fn | `data(b: Addr) -> Addr` | なし | Addr | 領域の先頭の番地を返す。長さ 0 のときは空番地のことがある（読む側は長さ 0 で番地を使わない） |
| fn | `empty() -> Addr` | なし | Addr | 空の Bytes（頭だけ。領域は確保しない）を作る |
| fn | `eq(a: Addr, b: Addr) -> Bool` | なし | Addr | バイト列が等しいか。早く抜ける（秘密の値の比較には ct_equal を使う） |
| fn | `extend(a: Addr, b: Addr)` | なし | Addr | a の末尾へ b の内容を追加する |
| fn | `free(b: Addr)` | なし | Addr | Bytes（cap > 0 のとき領域、続いて頭）を解放する。空番地は何もしない |
| fn | `from_raw(p: Addr, n: Int) -> Addr` | なし | Addr | p..p+n を写した Bytes（cap = len = n）を作る。n < 0 は異常停止。n == 0 なら p を読まない |
| fn | `get(b: Addr, i: Int, out: Addr) -> Int` | なし | Addr | 位置 i が範囲内なら out に値（0..=255）を書いて 1 を返し、範囲外は out を変えずに 0 を返す |
| fn | `is_empty(b: Addr) -> Bool` | なし | Addr | バイト数が 0 か |
| fn | `len(b: Addr) -> Int` | なし | Addr | バイト数を返す |
| fn | `push(b: Addr, v: Int)` | なし | Addr | v & 255 を末尾へ追加する |
| fn | `push_u16_be(b: Addr, v: Int)` | なし | Addr | v の下位 16 ビットをビッグエンディアンで末尾へ追加する |
| fn | `push_u32_be(b: Addr, v: Int)` | なし | Addr | v の下位 32 ビットをビッグエンディアンで末尾へ追加する |
| fn | `push_u32_le(b: Addr, v: Int)` | なし | Addr | v の下位 32 ビットをリトルエンディアンで末尾へ追加する |
| fn | `push_u64_be(b: Addr, v: Int)` | なし | Addr | v の 64 ビットをビッグエンディアンで末尾へ追加する |
| fn | `read_u32_be(b: Addr, off: Int, out: Addr) -> Int` | なし | Addr | off から 4 バイトをビッグエンディアンで読んで out に書き 1 を返す。範囲外（off < 0 または off + 4 > len）は out を変えずに 0 |
| fn | `set(b: Addr, i: Int, v: Int) -> Int` | なし | Addr | 位置 i を v に書き換える。0 = 成功、1 = 添字が範囲外、2 = 値が 0..=255 の範囲外（添字を先に調べる） |
| fn | `slice(b: Addr, s: Int, e: Int) -> Addr` | なし | Addr | [s, e) を写した新しい Bytes を返す。0 <= s <= e <= len でなければ空番地 |

### std.core.float_ops

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `abs(x: Float) -> Float` | なし |  | x の絶対値を返す（符号ビットを落とす。-0 は +0、NaN は NaN のまま） |
| fn | `ceil(x: Float) -> Float` | なし |  | x 以上で最小の整数値（Float）を返す。NaN・無限大・負のゼロ・2^52 以上はそのまま。(-1, 0) は -0、(0, 1] は 1 |
| fn | `floor(x: Float) -> Float` | なし |  | x 以下で最大の整数値（Float）を返す。NaN・無限大・負のゼロ・2^52 以上はそのまま。(-1, 0) は -1、[0, 1) は +0 |
| fn | `max(x: Float, y: Float) -> Float` | なし |  | 大きい方を返す。どちらかが NaN なら NaN。-0 は +0 より小さいものとして扱う |
| fn | `min(x: Float, y: Float) -> Float` | なし |  | 小さい方を返す。どちらかが NaN なら NaN。-0 は +0 より小さいものとして扱う |
| fn | `parse_float(s: &String) -> Result<Float, ParseError>` | なし |  | 10 進の数（符号・小数点・指数部は省略可）または nan / inf / infinity を Float にする。空白なし。空・不正・範囲外は Err |
| fn | `round(x: Float) -> Float` | なし |  | x に最も近い整数値（Float）を返す。ちょうど半分は 0 から遠い方へ。NaN・無限大・2^52 以上はそのまま。結果が 0 のときは x の符号を保つ |
| fn | `to_string(x: Float) -> String` | なし |  | x を往復する最短の 10 進表記（指数表記なし）にする。整数値は .0 付き。NaN は NaN、無限大は inf / -inf、負のゼロは -0.0 |

### std.core.int

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `rotl(x: Int, n: Int, w: Int) -> Int` | なし |  | x を幅 w（32 以外は 64）で n ビット左へ回した値を返す（分岐なし） |
| fn | `rotr(x: Int, n: Int, w: Int) -> Int` | なし |  | x を幅 w（32 以外は 64）で n ビット右へ回した値を返す（分岐なし） |
| fn | `rotr32(x: Int, n: Int) -> Int` | なし |  | x を幅 32 で n ビット右へ回した値を返す（分岐なし） |

### std.core.int_text

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `to_string(n: Int) -> String` | なし |  | n を 10 進の文字列にする（負数は先頭に - を付ける。最小値を含む全ての Int で正しく、失敗しない） |

### std.core.list

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `create(elem: Int) -> Addr` | なし | Addr | 空の一覧（頭だけ。領域は確保しない）を作る。要素の大きさ elem は 8 だけを受け付け、それ以外は異常停止 |
| fn | `create_with_cap(elem: Int, cap: Int) -> Addr` | なし | Addr | 初期容量 cap の空の一覧を作る（cap <= 0 は領域を確保しない）。要素の大きさ elem は 8 だけを受け付け、それ以外は異常停止 |
| fn | `free(l: Addr)` | なし | Addr | 一覧の入れ物（cap > 0 のとき領域、続いて頭）を解放する。要素は呼び出し側が先に捨てる。空番地は何もしない |
| fn | `get(l: Addr, i: Int) -> Addr` | なし | Addr | 位置 i の要素の番地を返す。範囲外（i < 0 または i >= len）は空番地。返した番地は次の push で無効になりうる |
| fn | `len(l: Addr) -> Int` | なし | Addr | 要素の数を返す |
| fn | `push(l: Addr, e: Addr)` | なし | Addr | e の指す語（8 バイト）を末尾へ写す。満ちていれば領域を（0 → 4 → 2 倍に）取り直し、古い領域を返す |
| fn | `sum_float(l: Addr) -> Float` | なし | Addr | Float の一覧の合計を先頭から順に求める。空は 0.0。最初の要素を初期値にするので [-0.0] の和は -0.0 |
| fn | `sum_int(l: Addr, out: Addr) -> Int` | なし | Addr | Int の一覧の合計を求める。あふれるなら足す前に検出して 1 を返し（out は変えない）、成功なら 0 を返して out に合計を書く（空は 0） |

### std.core.list_ops

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `insert<T: Copyable>(xs: &mut List<T>, i: Int, value: T) -> Bool` | なし |  | 位置 i の直前に値を挿入する。末尾への追加も許し、範囲外なら一覧を変えず false を返す |
| fn | `remove<T: Copyable>(xs: &mut List<T>, i: Int) -> Option<T>` | なし |  | 位置 i の要素を除き、元の値を返す。範囲外なら一覧を変えず None を返す |
| fn | `set<T>(xs: &mut List<T>, i: Int, value: T) -> Bool` | なし |  | 位置 i の値を置き換える。範囲外なら一覧を変えず false を返す |
| fn | `sort(xs: &mut List<Int>)` | なし |  | 整数を昇順に安定整列する。同じ値は追い越さず、より大きな値だけを右にずらす |

### std.core.map

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `Map` { names: List<String>, slots: List<V> } |  |  |  |
| struct | `Set` { items: List<String> } |  |  |  |
| method | `Map<V>.contains_key<V>(self: &Map<V>, key: &String) -> Bool` | なし |  | キーがあるかを返す |
| method | `Map<V>.get<V>(self: &Map<V>, key: &String) -> Option<V>` | なし |  | キーの値の複製を返す。キーが無ければ None |
| method | `Map<V>.insert<V>(self: &mut Map<V>, key: String, value: V) -> Bool` | なし |  | キーに値を結ぶ。キーが無ければ末尾に加えて true、既にあれば値を置き換えて（位置は変えず）false を返す |
| method | `Map<V>.is_empty<V>(self: &Map<V>) -> Bool` | なし |  | 組が 1 つも無いかを返す |
| method | `Map<V>.keys<V>(self: &Map<V>) -> List<String>` | なし |  | キーを挿入順に並べた一覧（複製）を返す |
| method | `Map<V>.len<V>(self: &Map<V>) -> Int` | なし |  | 組の数を返す |
| method | `Map<V>.new<V>() -> Map<V>` | なし |  | 空の対応表を作る |
| method | `Map<V>.remove<V>(self: &mut Map<V>, key: &String) -> Option<V>` | なし |  | キーの組を除き、元の値を返す。残りの順序は変えない。キーが無ければ対応表を変えず None を返す |
| method | `Map<V>.values<V>(self: &Map<V>) -> List<V>` | なし |  | 値をキーと同じ順に並べた一覧（複製）を返す |
| method | `Set.add(self: &mut Set, item: String) -> Bool` | なし |  | 要素を加える。無ければ末尾に加えて true、既にあれば集合を変えず false を返す |
| method | `Set.contains(self: &Set, item: &String) -> Bool` | なし |  | 要素があるかを返す |
| method | `Set.is_empty(self: &Set) -> Bool` | なし |  | 要素が 1 つも無いかを返す |
| method | `Set.len(self: &Set) -> Int` | なし |  | 要素の数を返す |
| method | `Set.new() -> Set` | なし |  | 空の集合を作る |
| method | `Set.remove(self: &mut Set, item: &String) -> Bool` | なし |  | 要素を除く。残りの順序は変えない。あれば true、無ければ集合を変えず false を返す |
| method | `Set.to_list(self: &Set) -> List<String>` | なし |  | 要素を加えた順に並べた一覧（複製）を返す |

### std.core.path

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `file_name(p: Addr, n: Int) -> Addr` | なし | Addr | Path.file_name: 最後の成分が通常の名前ならその文字列、根・空・"."・".." なら空番地 |
| fn | `join(ap: Addr, al: Int, bp: Addr, bl: Int) -> Addr` | なし | Addr | Path.join: b が根（'/' で始まる）なら b、a が空なら b、そうでなければ a と b を '/' で（a が '/' で終わるなら区切りを足さずに）つなぐ |
| fn | `parent(p: Addr, n: Int) -> Addr` | なし | Addr | Path.parent: 最後の成分を取り除いた文字列。根と空は空番地（親なし）。成分が 1 つだけの相対パスは空文字列 |

### std.core.string

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `byte_len(s: Addr) -> Int` | なし | Addr | UTF-8 のバイト数を返す（定数時間）。バイト位置を要求する API にはこの値を使う |
| fn | `bytes(s: Addr) -> Int` | なし | Addr | バイト数を返す |
| fn | `char_count(s: Addr) -> Int` | なし | Addr | Unicode のスカラー値の数を走査して数える（長さに比例） |
| fn | `clone(s: Addr) -> Addr` | なし | Addr | 文字列の複製を返す（cap = len の新しい 2 つの塊） |
| fn | `cmp(a: Addr, b: Addr) -> Int` | なし | Addr | バイト列の辞書順で比べる（-1・0・1。Rust の str::cmp と同じ） |
| fn | `concat(a: Addr, b: Addr) -> Addr` | なし | Addr | a の後ろに b をつないだ新しい文字列を返す |
| fn | `data(s: Addr) -> Addr` | なし | Addr | 中身の先頭の番地を返す（長さ 0 のときは空番地でありうる。読む側は長さ 0 なら使わない） |
| fn | `eq(a: Addr, b: Addr) -> Bool` | なし | Addr | バイト列が等しいか |
| fn | `free(s: Addr)` | なし | Addr | 文字列の中身（cap > 0 のとき）と頭を解放する。空番地は何もしない |
| fn | `from_utf8(p: Addr, n: Int, info: Addr) -> Addr` | なし | Addr | p から n バイトが正しい UTF-8 なら new(p, n)。不正なら null を返し、info[+0] に valid_up_to、info[+8] に error_len（末尾で切れた列は 0）を書く（Rust の FromUtf8Error と同じ） |
| fn | `is_empty(s: Addr) -> Bool` | なし | Addr | バイト数が 0 か |
| fn | `len(s: Addr) -> Int` | なし | Addr | Unicode のスカラー値の数を返す（続きのバイト 0b10xxxxxx でないバイトの数） |
| fn | `lines(s: Addr) -> Addr` | なし | Addr | LF で分けた行の一覧（List<String>）を返す。最後の空の行は落とし、各行の末尾の CR を 1 つ外す（src/shared/text.rs の lines と同じ） |
| fn | `new(p: Addr, n: Int) -> Addr` | なし | Addr | p から n バイトを複写して文字列を作る（UTF-8 の検証をしない。n < 0 は異常停止） |
| fn | `new_lossy(p: Addr, n: Int) -> Addr` | なし | Addr | p から n バイトで文字列を作る。不正な列は置換文字 U+FFFD にする（Rust の from_utf8_lossy と同じ）。n < 0 は異常停止 |
| fn | `parse_int(s: Addr, out: Addr) -> Int` | なし | Addr | 先頭の - と数字だけを整数として読む。成功なら 1 を返して out に値を書き、失敗（空・符号だけ・数字以外・i64 の範囲外）なら 0 を返して out を変えない |
| fn | `trim(s: Addr) -> Addr` | なし | Addr | 前後の White_Space を除いた新しい文字列を返す（Rust の str::trim と同じ） |
| fn | `valid_utf8(p: Addr, n: Int) -> Bool` | なし | Addr | p から n バイトが正しい UTF-8（過長・サロゲート・U+10FFFF 超を含まない）か |

### std.core.string_text

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `concat(a: &String, b: &String) -> String` | なし |  | a の直後に b を続けた新しい文字列を返す（引数は変えない。失敗しない） |
| fn | `contains(s: &String, pat: &String) -> Bool` | なし |  | s に部分文字列 pat が含まれるかを返す（pat が空なら常に true） |
| fn | `ends_with(s: &String, suffix: &String) -> Bool` | なし |  | s が suffix で終わるかを返す（suffix が空なら常に true） |
| fn | `join(items: &List<String>, sep: &String) -> String` | なし |  | items の要素を sep でつないだ新しい文字列を返す（空の一覧は空文字列、要素 1 つは sep なし。引数は変えない。失敗しない） |
| fn | `replace(s: &String, from: &String, to: &String) -> String` | なし |  | s 内の from を左から非重複にすべて to へ置換した新しい文字列を返す（from が空なら無変更） |
| fn | `split(s: &String, sep: &String) -> List<String>` | なし |  | s を sep で分割した一覧を返す（sep が空なら Unicode スカラー値ごと、空文字列は空一覧） |
| fn | `starts_with(s: &String, prefix: &String) -> Bool` | なし |  | s が prefix で始まるかを返す（prefix が空なら常に true） |
| fn | `substring(s: &String, start: Int, end: Int) -> Result<String, String>` | なし |  | s の Unicode スカラー値単位の半開区間 [start, end) を切り出す（範囲不正・範囲外は Err） |
| fn | `to_lower(s: &String) -> String` | なし |  | s 内の ASCII 英大文字 A-Z のみを小文字 a-z へ変換した新しい文字列を返す |
| fn | `to_upper(s: &String) -> String` | なし |  | s 内の ASCII 英小文字 a-z のみを大文字 A-Z へ変換した新しい文字列を返す |

### std.crypto

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| enum | `AeadError` { InvalidKeyLength, InvalidNonceLength, InputTooShort, InputTooLong, AuthenticationFailed } |  |  |  |
| struct | `Aes128GcmKey` { key: Secret } |  |  |  |
| struct | `Aes256GcmKey` { key: Secret } |  |  |  |
| struct | `ChaCha20Poly1305Key` { key: Secret } |  |  |  |
| enum | `EcdhP256Error` { InvalidPrivateKey, InvalidPublicKey } |  |  |  |
| struct | `EcdhP256PrivateKey` { key: Secret } |  |  |  |
| struct | `EcdhP256PublicKey` { bytes: Bytes } |  |  |  |
| enum | `EcdsaP256Error` { InvalidPrivateKey, InvalidPublicKey, InvalidSignature, SigningFailed } |  |  |  |
| struct | `EcdsaP256PrivateKey` { key: Secret } |  |  |  |
| struct | `EcdsaP256PublicKey` { bytes: Bytes } |  |  |  |
| struct | `EcdsaP256Signature` { r: Bytes, s: Bytes } |  |  |  |
| struct | `HkdfSha256Prk` { key: Secret } |  |  |  |
| struct | `HkdfSha384Prk` { key: Secret } |  |  |  |
| struct | `Nonce96` { bytes: Bytes } |  |  |  |
| struct | `Secret` { data: Bytes } |  |  |  |
| struct | `Sha256` { state: List<Int>, buffer: Bytes, total_len: Int } |  |  |  |
| struct | `Sha384` { state: List<Int>, buffer: Bytes, total_len: Int } |  |  |  |
| struct | `X25519Error` { invalid_key_length: Bool } |  |  |  |
| struct | `X25519PrivateKey` { key: Secret } |  |  |  |
| struct | `X25519PublicKey` { bytes: Bytes } |  |  |  |
| method | `Aes128GcmKey.from_secret(key: Secret) -> Result<Aes128GcmKey, AeadError>` | なし |  | 16 バイトの秘密から AES-128-GCM の鍵を作る |
| method | `Aes256GcmKey.from_secret(key: Secret) -> Result<Aes256GcmKey, AeadError>` | なし |  | 32 バイトの秘密から AES-256-GCM の鍵を作る |
| method | `ChaCha20Poly1305Key.from_secret(key: Secret) -> Result<ChaCha20Poly1305Key, AeadError>` | なし |  | 32 バイトの秘密から ChaCha20-Poly1305 の鍵を作る |
| method | `EcdhP256PrivateKey.from_secret(key: Secret) -> Result<EcdhP256PrivateKey, EcdhP256Error>` | なし |  | 32 バイトの秘密を 1 以上 n 未満のスカラーとして取り込む |
| method | `EcdhP256PublicKey.from_bytes(encoded: &Bytes) -> Result<EcdhP256PublicKey, EcdhP256Error>` | なし |  | SEC 1 の非圧縮点（65 バイト）を曲線上の点として検査して取り込む |
| method | `EcdhP256PublicKey.to_bytes(self: &EcdhP256PublicKey) -> Bytes` | なし |  | 公開鍵を SEC 1 の非圧縮点（65 バイト）で返す |
| method | `EcdsaP256PrivateKey.from_secret(key: Secret) -> Result<EcdsaP256PrivateKey, EcdsaP256Error>` | なし |  | 32 バイトの秘密を 1 以上 n 未満のスカラーとして取り込む |
| method | `EcdsaP256PublicKey.from_bytes(encoded: &Bytes) -> Result<EcdsaP256PublicKey, EcdsaP256Error>` | なし |  | SEC 1 の非圧縮点（65 バイト）を検査して公開鍵として取り込む |
| method | `EcdsaP256PublicKey.to_bytes(self: &EcdsaP256PublicKey) -> Bytes` | なし |  | 公開鍵を SEC 1 の非圧縮点（65 バイト）で返す |
| method | `EcdsaP256Signature.from_der(encoded: &Bytes) -> Result<EcdsaP256Signature, EcdsaP256Error>` | なし |  | DER の署名を厳密に読み、r と s が 1 以上 n 未満であることを確かめる |
| method | `EcdsaP256Signature.to_der(self: &EcdsaP256Signature) -> Bytes` | なし |  | 署名を最短の DER（最大 72 バイト）で返す |
| method | `Nonce96.from_slice(b: &Bytes) -> Result<Nonce96, AeadError>` | なし |  | 12 バイトのバイト列から nonce を作る |
| method | `Secret.byte_len(self: &Secret) -> Int` | なし |  | 中身のバイト列の長さを返す（定数時間）。バイト位置を要求する API にはこの値を使う |
| method | `Secret.expose(self: &Secret) -> Bytes` | なし |  | 中身のバイト列の複製を返す（秘密の明示的な取り出し） |
| method | `Secret.from_bytes(b: Bytes) -> Secret` | なし |  | バイト列を取り込んで秘密にする |
| method | `Sha256.finalize(self: &mut Sha256) -> Bytes` | なし |  | パディングを適用し 32 バイトのダイジェストを返す |
| method | `Sha256.new() -> Sha256` | なし |  | SHA-256 コンテキストを初期化する |
| method | `Sha256.update(self: &mut Sha256, data: &Bytes)` | なし |  | バイト列を追加して状態を更新する |
| method | `Sha384.finalize(self: &mut Sha384) -> Bytes` | なし |  | パディングを適用し 48 バイトのダイジェストを返す |
| method | `Sha384.new() -> Sha384` | なし |  | SHA-384 コンテキストを初期化する |
| method | `Sha384.update(self: &mut Sha384, data: &Bytes)` | なし |  | バイト列を追加して状態を更新する |
| method | `X25519Error.is_all_zero_shared_secret(self: &X25519Error) -> Bool` | なし |  | 共有値が全ゼロだったか確かめる |
| method | `X25519Error.is_invalid_key_length(self: &X25519Error) -> Bool` | なし |  | 鍵長の誤りか確かめる |
| method | `X25519PrivateKey.from_secret(key: Secret) -> Result<X25519PrivateKey, X25519Error>` | なし |  | 32 バイトの秘密を X25519 秘密鍵に取り込む |
| method | `X25519PublicKey.as_bytes(self: &X25519PublicKey) -> Bytes` | なし |  | X25519 公開鍵の 32 バイトを返す |
| method | `X25519PublicKey.from_bytes(bytes: Bytes) -> Result<X25519PublicKey, X25519Error>` | なし |  | 32 バイトのバイト列を X25519 公開鍵に取り込む |
| fn | `aes128_gcm_open(key: &Aes128GcmKey, nonce: &Nonce96, aad: &Bytes, sealed: &Bytes) -> Result<Secret, AeadError>` | なし |  | AES-128-GCM のタグを検証し、成功したときだけ復号した平文を返す |
| fn | `aes128_gcm_seal(key: &Aes128GcmKey, nonce: Nonce96, aad: &Bytes, plaintext: &Secret) -> Result<Bytes, AeadError>` | なし |  | AES-128-GCM で暗号化し、暗号文にタグ 16 バイトを連結して返す |
| fn | `aes256_gcm_open(key: &Aes256GcmKey, nonce: &Nonce96, aad: &Bytes, sealed: &Bytes) -> Result<Secret, AeadError>` | なし |  | AES-256-GCM のタグを検証し、成功したときだけ復号した平文を返す |
| fn | `aes256_gcm_seal(key: &Aes256GcmKey, nonce: Nonce96, aad: &Bytes, plaintext: &Secret) -> Result<Bytes, AeadError>` | なし |  | AES-256-GCM で暗号化し、暗号文にタグ 16 バイトを連結して返す |
| fn | `chacha20_poly1305_open(key: &ChaCha20Poly1305Key, nonce: &Nonce96, aad: &Bytes, sealed: &Bytes) -> Result<Secret, AeadError>` | なし |  | ChaCha20-Poly1305 のタグを検証し、成功したときだけ復号した平文を返す |
| fn | `chacha20_poly1305_seal(key: &ChaCha20Poly1305Key, nonce: Nonce96, aad: &Bytes, plaintext: &Secret) -> Result<Bytes, AeadError>` | なし |  | ChaCha20-Poly1305 で暗号化し、暗号文にタグ 16 バイトを連結して返す |
| fn | `ecdh_p256_public_key(private: &EcdhP256PrivateKey) -> EcdhP256PublicKey` | なし |  | 秘密鍵から公開鍵を導出する |
| fn | `ecdh_p256_shared_secret(private: &EcdhP256PrivateKey, peer: &EcdhP256PublicKey) -> Secret` | なし |  | 共有点の X 座標を 32 バイトの秘密として返す（検証済みの点と範囲内の鍵だけが入口） |
| fn | `ecdsa_p256_public_key(private: &EcdsaP256PrivateKey) -> EcdsaP256PublicKey` | なし |  | 秘密鍵から公開鍵を導出する |
| fn | `ecdsa_p256_sign(private: &EcdsaP256PrivateKey, message: &Bytes) -> Result<EcdsaP256Signature, EcdsaP256Error>` | なし |  | メッセージを SHA-256 でハッシュし、RFC 6979 の決定的な nonce で署名する |
| fn | `ecdsa_p256_verify(public: &EcdsaP256PublicKey, message: &Bytes, signature: &EcdsaP256Signature) -> Bool` | なし |  | 署名を検証する（形が正しくても照合に失敗すれば false） |
| fn | `hkdf_expand_sha256(prk: &HkdfSha256Prk, info: &Bytes, out_len: Int) -> Secret` | なし |  | HKDF-SHA-256 の Expand で出力鍵素材 OKM を作る |
| fn | `hkdf_expand_sha384(prk: &HkdfSha384Prk, info: &Bytes, out_len: Int) -> Secret` | なし |  | HKDF-SHA-384 の Expand で出力鍵素材 OKM を作る |
| fn | `hkdf_extract_sha256(salt: Option<Secret>, ikm: &Secret) -> HkdfSha256Prk` | なし |  | HKDF-SHA-256 の Extract で擬似乱数鍵 PRK を作る |
| fn | `hkdf_extract_sha384(salt: Option<Secret>, ikm: &Secret) -> HkdfSha384Prk` | なし |  | HKDF-SHA-384 の Extract で擬似乱数鍵 PRK を作る |
| fn | `hmac_sha256(key: &Secret, message: &Bytes) -> Secret` | なし |  | HMAC-SHA-256 を計算する |
| fn | `pbkdf2_sha256(password: &Secret, salt: &Bytes, iterations: Int, dk_len: Int) -> Secret` | task.suspend |  | PBKDF2-HMAC-SHA-256 で鍵を導出する |
| fn | `sha256(data: &Bytes) -> Bytes` | なし |  | データ全体の SHA-256 ダイジェスト (32 バイト) を計算する |
| fn | `sha256_compress(st: &List<Int>, data: &Bytes, block_count: Int) -> List<Int>` | なし |  | 64 バイトブロックを block_count 個圧縮した次の状態を返す |
| fn | `sha384(data: &Bytes) -> Bytes` | なし |  | データ全体の SHA-384 ダイジェスト (48 バイト) を計算する |
| fn | `sha512_compress(st: &List<Int>, data: &Bytes, block_count: Int) -> List<Int>` | なし |  | 128 バイトブロックを block_count 個圧縮した次の状態を返す |
| fn | `verify_hmac_sha256(key: &Secret, message: &Bytes, expected: &Bytes) -> Bool` | なし |  | HMAC-SHA-256 を定数時間で照合する |
| fn | `x25519_public_key(private: &X25519PrivateKey) -> X25519PublicKey` | なし |  | X25519 の秘密鍵から公開鍵を導出する |
| fn | `x25519_shared_secret(private: &X25519PrivateKey, peer: &X25519PublicKey) -> Result<Secret, X25519Error>` | なし |  | X25519 の共有値を導出し、全ゼロなら失敗する |

### std.http

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `HttpConn` { stream: TcpStream, stage: Atomic<Int> } |  |  |  |
| enum | `HttpError` { BadRequest, UriTooLong, HeadersTooLarge, BodyTooLarge, NotImplemented, VersionNotSupported, ExpectationFailed, Timeout } |  |  |  |
| struct | `HttpHeader` { h_name: String, h_value: Bytes } |  |  |  |
| struct | `HttpParser` { lim_line: Int, lim_head: Int, lim_count: Int, lim_body: Int, lim_chunk: Int, lim_encoded: Int, phase: Int, failed: Int, used: Int, line: Bytes, line_len: Int, spaces: Int, head_bytes: Int, count: Int, stored: Int, method: String, target: Bytes, query_pos: Int, version: Int, headers: List<HttpHeader>, body: Bytes, cl: Int, te: Bool, hosts: Int, expect: Int, remaining: Int, encoded: Int, digits: Int, size: Int, lead_zero: Bool, chunk_len: Int, trailer: Bool } |  |  |  |
| enum | `HttpProgress` { NeedMore, Done(HttpRequest, Int) } |  |  |  |
| struct | `HttpRequest` { req_method: String, req_target: Bytes, req_query_pos: Int, req_version: Int, req_headers: List<HttpHeader>, req_body: Bytes } |  |  |  |
| struct | `HttpRequestHead` { head_method: String, head_target: Bytes, head_query_pos: Int, head_version: Int, head_headers: List<HttpHeader> } |  |  |  |
| struct | `HttpResponse` { res_status: Int, res_headers: List<HttpHeader>, res_body: Bytes } |  |  |  |
| method | `HttpError.status(self: &HttpError) -> Int` | なし |  | 応答の状態コード（表で固定。ADR 0032 決定 2-2） |
| method | `HttpHeader.name(self: &HttpHeader) -> String` | なし |  | 見出しの名前（小文字） |
| method | `HttpHeader.value(self: &HttpHeader) -> Bytes` | なし |  | 見出しの値（前後の OWS を除いた生のバイト列） |
| method | `HttpParser.consumed(self: &HttpParser) -> Int` | なし |  | いまの要求のために消費したバイト数（feed をまたいだ合計。失敗のときは失敗の前まで） |
| method | `HttpParser.feed(self: &mut HttpParser, data: &Bytes, start: Int) -> Result<HttpProgress, HttpError>` | なし |  | data の start 以降を解釈の状態に足す。要求が完成したら、その要求と data の中の次の位置を返す（残りは写さない）。足りなければ NeedMore。解釈の失敗は Err で、以後も同じ Err |
| method | `HttpParser.head(self: &HttpParser) -> Option<HttpRequestHead>` | なし |  | パーサーが検証した要求ヘッド（リクエスト行・ヘッダー）を取り出す（見出し検証完了前は None） |
| method | `HttpParser.held(self: &HttpParser) -> Int` | なし |  | 保持しているバイト数（未完の行・解釈した要求の行と見出し・復号した本文の和） |
| method | `HttpParser.in_body(self: &HttpParser) -> Bool` | なし |  | 見出しを読み終え、本文を読んでいるか（時間の上限の段階を分けるため） |
| method | `HttpParser.request_head(self: &HttpParser) -> Option<HttpRequestHead>` | なし |  | パーサーが検証した要求ヘッド（リクエスト行・ヘッダー）を取り出す（見出し検証完了前は None） |
| method | `HttpParser.wants_continue(self: &HttpParser) -> Bool` | なし |  | HTTP/1.1 の Expect: 100-continue の要求の見出しを上限の検査まで通し、本文を読んでいるか（100 Continue を送ってよいか） |
| method | `HttpRequest.body(self: &HttpRequest) -> Bytes` | なし |  | 復号した本文 |
| method | `HttpRequest.body_len(self: &HttpRequest) -> Int` | なし |  | 復号した本文の長さ |
| method | `HttpRequest.head(self: &HttpRequest) -> HttpRequestHead` | なし |  | 検証済みの要求ヘッド（リクエスト行・ヘッダー）を取り出す |
| method | `HttpRequest.header(self: &HttpRequest, name: &String) -> Option<Bytes>` | なし |  | 名前（大文字小文字を区別しない）が一致する最初の見出しの値 |
| method | `HttpRequest.headers(self: &HttpRequest) -> List<HttpHeader>` | なし |  | 見出しの並び（届いた順。名前は小文字。トレーラーは含まない） |
| method | `HttpRequest.method(self: &HttpRequest) -> String` | なし |  | メソッド（token。大文字小文字はそのまま） |
| method | `HttpRequest.path(self: &HttpRequest) -> Bytes` | なし |  | 対象の `?` の前（百分率の符号は解かず、正規化もしない。`OPTIONS *` は `*`） |
| method | `HttpRequest.query(self: &HttpRequest) -> Bytes` | なし |  | 対象の最初の `?` の後（無ければ空） |
| method | `HttpRequest.request_head(self: &HttpRequest) -> HttpRequestHead` | なし |  | 検証済みの要求ヘッド（リクエスト行・ヘッダー）を取り出す |
| method | `HttpRequest.target(self: &HttpRequest) -> Bytes` | なし |  | 要求対象（request-target。正規化せずそのまま。`OPTIONS *` は `*`） |
| method | `HttpRequest.version(self: &HttpRequest) -> Int` | なし |  | 版（HTTP/1.0 は 10、HTTP/1.1 は 11） |
| method | `HttpRequestHead.bytes(self: &HttpRequestHead) -> Bytes` | なし |  | リクエスト行と全見出しをワイヤ形式のバイト列として返す |
| method | `HttpRequestHead.header(self: &HttpRequestHead, name: &String) -> Option<Bytes>` | なし |  | 名前（大文字小文字を区別しない）が一致する最初の見出しの値 |
| method | `HttpRequestHead.headers(self: &HttpRequestHead) -> List<HttpHeader>` | なし |  | 見出しの並び（届いた順。名前は小文字。トレーラーは含まない） |
| method | `HttpRequestHead.method(self: &HttpRequestHead) -> String` | なし |  | メソッド（token。大文字小文字はそのまま） |
| method | `HttpRequestHead.path(self: &HttpRequestHead) -> Bytes` | なし |  | 対象の `?` の前（百分率の符号は解かず、正規化もしない。`OPTIONS *` は `*`） |
| method | `HttpRequestHead.query(self: &HttpRequestHead) -> Bytes` | なし |  | 対象の最初の `?` の後（無ければ空） |
| method | `HttpRequestHead.target(self: &HttpRequestHead) -> Bytes` | なし |  | 要求対象（request-target。正規化せずそのまま。`OPTIONS *` は `*`） |
| method | `HttpRequestHead.version(self: &HttpRequestHead) -> Int` | なし |  | 版（HTTP/1.0 は 10、HTTP/1.1 は 11） |
| method | `HttpResponse.body(self: &HttpResponse) -> Bytes` | なし |  | 本文 |
| method | `HttpResponse.headers(self: &HttpResponse) -> List<HttpHeader>` | なし |  | 見出しの並び（足した順） |
| method | `HttpResponse.new(status: Int, body: Bytes) -> HttpResponse` | なし |  | 状態と本文から応答を作る（見出しの検査・Content-Length・Connection の付与は送る側。6-3g-c） |
| method | `HttpResponse.status(self: &HttpResponse) -> Int` | なし |  | 状態コード |
| method | `HttpResponse.with_header(self: HttpResponse, name: &String, value: &Bytes) -> HttpResponse` | なし |  | 見出しを 1 つ足した応答を返す（名前・値の検査は送る側。ADR 0032 決定 6） |
| fn | `abort_conn(c: HttpConn, limits: &HttpLimits)` | clock, net.server, task |  | 異常停止した接続の後始末。読み取り中・ハンドラ中は固定の 500（Connection: close、本文なし）を書いて閉じ、送信中・待ちは何も書かずに閉じる（ADR 0032 決定 3-2） |
| fn | `conn(s: TcpStream) -> HttpConn` | なし |  | 接続を HttpConn に包む（送信の段階は待ち）。ルートへ移して serve_conn・abort_conn で使う |
| fn | `default_limits() -> HttpLimits` | なし |  | 上限の既定値（std.http.limits の defaults）を返す |
| fn | `parser(limits: &HttpLimits) -> HttpParser` | なし |  | limits の解釈の上限を持つ、空の増分の解釈器を作る |
| fn | `serve_conn(c: &HttpConn, limits: &HttpLimits, h: call fn(&HttpRequest) -> HttpResponse)` | of(h), clock, net.server, task |  | 1 つの接続の要求を順に読み、ハンドラを呼び、応答を送る（持続接続・パイプライン・100-continue・時間と回数の上限・応答の検査） |

### std.http.limits

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `HttpLimits` { lim_request_line: Int, lim_head: Int, lim_headers: Int, lim_body: Int, lim_chunk_line: Int, lim_encoded_body: Int, lim_conns: Int, lim_backlog: Int, lim_head_ms: Int, lim_body_ms: Int, lim_handler_ms: Int, lim_send_ms: Int, lim_idle_ms: Int, lim_requests: Int, lim_response_body: Int } |  |  |  |
| method | `HttpLimits.backlog(self: &HttpLimits) -> Int` | なし |  | 待ち行列（net.listen の backlog。6-3g-c） |
| method | `HttpLimits.body(self: &HttpLimits) -> Int` | なし |  | 本文の大きさ（Content-Length、または分割した転送の復号した長さの合計。バイト）。超えたら 413 |
| method | `HttpLimits.body_ms(self: &HttpLimits) -> Int` | なし |  | 本文を読み終えるまでの時間（ミリ秒。6-3g-c） |
| method | `HttpLimits.chunk_line(self: &HttpLimits) -> Int` | なし |  | 分割した転送の大きさの行の長さ（CRLF を含む。バイト）。超えたら 400 |
| method | `HttpLimits.conns(self: &HttpLimits) -> Int` | なし |  | 同時の接続の数（task.roots の limit。6-3g-c） |
| method | `HttpLimits.encoded_body(self: &HttpLimits) -> Int` | なし |  | 符号化した本文の大きさ（本文の部分として受け取ったバイト数。大きさの行・塊の後の CRLF・最後の塊・トレーラーを含む）。超えたら 413 |
| method | `HttpLimits.handler_ms(self: &HttpLimits) -> Int` | なし |  | ハンドラの時間（ミリ秒。6-3g-c） |
| method | `HttpLimits.head(self: &HttpLimits) -> Int` | なし |  | 見出しの部分の大きさ（バイト。要求の行を除き、トレーラーを含む。各行の CRLF を数え、終わりの空行は数えない）。超えたら 431 |
| method | `HttpLimits.head_ms(self: &HttpLimits) -> Int` | なし |  | 見出しを読み終えるまでの時間（ミリ秒。6-3g-c） |
| method | `HttpLimits.headers(self: &HttpLimits) -> Int` | なし |  | 見出しの数（トレーラーを含む）。超えたら 431 |
| method | `HttpLimits.idle_ms(self: &HttpLimits) -> Int` | なし |  | 接続を保ったまま次の要求の最初のバイトを待つ時間（ミリ秒。6-3g-c） |
| method | `HttpLimits.memory_bound(self: &HttpLimits) -> Int` | なし |  | 同時の接続がすべて上限いっぱいのときの最悪のメモリ（バイト。ADR 0032 決定 4-4・補足 B-1: 接続数 × (2 × (要求の行 + 見出しの部分 + 本文 + 応答の本文) + 読みのバッファ 64 KiB + S_http 16 KiB)。2 × は要求の完成時の写しと、応答の組み立て（render）の写しの分）。起動の時に標準エラーへ出す行の値（出す側は 6-4） |
| method | `HttpLimits.request_line(self: &HttpLimits) -> Int` | なし |  | 要求の行（メソッド・対象・版。CRLF を除く）の長さ（バイト）。超えたら 414（対象が長い）か 400 |
| method | `HttpLimits.requests(self: &HttpLimits) -> Int` | なし |  | 1 つの接続の要求の数（6-3g-c） |
| method | `HttpLimits.response_body(self: &HttpLimits) -> Int` | なし |  | 応答の本文の大きさ（バイト。6-3g-c） |
| method | `HttpLimits.send_ms(self: &HttpLimits) -> Int` | なし |  | 応答を送り終えるまでの時間（ミリ秒。6-3g-c） |
| method | `HttpLimits.with_backlog(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | backlog だけを v に変えた値を返す |
| method | `HttpLimits.with_body(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | body だけを v に変えた値を返す |
| method | `HttpLimits.with_body_ms(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | body_ms だけを v に変えた値を返す |
| method | `HttpLimits.with_chunk_line(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | chunk_line だけを v に変えた値を返す |
| method | `HttpLimits.with_conns(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | conns だけを v に変えた値を返す |
| method | `HttpLimits.with_encoded_body(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | encoded_body だけを v に変えた値を返す |
| method | `HttpLimits.with_handler_ms(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | handler_ms だけを v に変えた値を返す |
| method | `HttpLimits.with_head(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | head だけを v に変えた値を返す |
| method | `HttpLimits.with_head_ms(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | head_ms だけを v に変えた値を返す |
| method | `HttpLimits.with_headers(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | headers だけを v に変えた値を返す |
| method | `HttpLimits.with_idle_ms(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | idle_ms だけを v に変えた値を返す |
| method | `HttpLimits.with_request_line(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | request_line だけを v に変えた値を返す |
| method | `HttpLimits.with_requests(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | requests だけを v に変えた値を返す |
| method | `HttpLimits.with_response_body(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | response_body だけを v に変えた値を返す |
| method | `HttpLimits.with_send_ms(self: HttpLimits, v: Int) -> HttpLimits` | なし |  | send_ms だけを v に変えた値を返す |
| fn | `defaults() -> HttpLimits` | なし |  | 上限の既定値（ADR 0020 決定 4、ADR 0032 決定 4-1）を持つ HttpLimits を返す |

### std.json

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `JsonField` { field_name: String, field_index: Int } |  |  |  |
| enum | `JsonNode` { Null, Bool(Bool), Int(Int), Float(Float), Str(String), Array(List<Int>), Object(List<JsonField>) } |  |  |  |
| struct | `JsonValue` { value_nodes: List<JsonNode>, value_root: Int } |  |  |  |
| method | `JsonField.index(self: &JsonField) -> Int` | なし |  | 子のインデックスを読む |
| method | `JsonField.name(self: &JsonField) -> String` | なし |  | キーを写す |
| method | `JsonField.new(name: String, index: Int) -> JsonField` | なし |  | キーと子のインデックスを組にする |
| method | `JsonValue.new(nodes: List<JsonNode>, root: Int) -> JsonValue` | なし |  | 平坦表を所有する。検証は stringify で行う |
| method | `JsonValue.nodes(self: &JsonValue) -> List<JsonNode>` | なし |  | 再帰しないノード表を写す |
| method | `JsonValue.root(self: &JsonValue) -> Int` | なし |  | 根のインデックスを読む |
| fn | `parse(data: &Bytes) -> Result<JsonValue, Int>` | なし |  | 深さ64までの JSON を明示フレームで読む |
| fn | `stringify(value: &JsonValue) -> Result<Bytes, Int>` | なし |  | 不正な参照・循環・深さ65・非有限数・重複キーを拒否し反復で書く |

### std.os.alloc

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `alloc(size: Int, align: Int) -> Addr` | なし | Addr | size バイト・align 境界の領域を確保する（ネイティブの raw.alloc の実体）。複数スレッド時は排他の下で行う |
| fn | `enable_mt()` | なし |  | 複数スレッドが動き始める前に呼び、確保器の排他を有効にする |
| fn | `free(a: Addr, size: Int, align: Int)` | なし | Addr | alloc で得た領域を返す（ネイティブの raw.free の実体）。複数スレッド時は排他の下で行う |
| fn | `live_blocks() -> Int` | なし |  | 生きているブロックの数（SIGIL_RT_LIVE の sigil_blocks=）。複数スレッド時は排他の下で読む |

### std.os.clock

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| enum | `ClockAdjustError` { PermissionDenied, InvalidArg, OutOfRange, Unsupported, Other(Int) } |  |  |  |
| struct | `ClockSlewStatus` { clock_state: Int, applied_rate_ppb: Int } |  |  |  |
| fn | `monotonic_nanos() -> Option<Int>` | なし |  | clock_gettime(CLOCK_MONOTONIC = 1) の時刻を整数ナノ秒で返す。取得失敗または Int の範囲外は None |
| fn | `monotonic_resolution_nanos() -> Option<Int>` | clock |  | 単調時計の分解能を正の整数ナノ秒で取得する |
| fn | `os_clock_realtime_seconds() -> Result<Int, Int>` | clock |  | clock_gettime(CLOCK_REALTIME = 0) を発行し、Unix 秒を取得する。失敗時は負の errno を Err で返す |
| fn | `realtime_resolution_nanos() -> Option<Int>` | clock |  | 壁時計の分解能を正の整数ナノ秒で取得する |
| fn | `slew_realtime(rate_ppb: Int) -> Result<ClockSlewStatus, ClockAdjustError>` | clock_adjust |  | CAP_SYS_TIME を持つ補正主体が壁時計の周波数補正を ±500 ppm 以内で設定する。0 で解除する |
| fn | `step_realtime(unix_sec: Int, nsec: Int) -> Result<Unit, ClockAdjustError>` | clock_adjust |  | CAP_SYS_TIME を持つ補正主体が稼働前に壁時計を設定する |
| fn | `unix_nanos() -> Option<Int>` | clock |  | Unix エポックからの壁時計を整数ナノ秒で取得する |
| fn | `unix_seconds() -> Option<Int>` | clock |  | OS 壁時計から Unix 秒を取得し、有効範囲内の場合のみ Some で返す |

### std.os.console

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `err(message: &String)` | console |  | 診断メッセージの UTF-8 バイト列と末尾の改行を標準エラー（fd 2）に書く。失敗は返さない |
| fn | `log(buf: Addr, len: Int)` | console | Addr | 標準出力（fd 1）へ buf の len バイトと改行を書く。失敗は返さない |
| fn | `read_line() -> Option<String>` | console |  | 標準入力から改行を除いた UTF-8 の1行を返す。EOF は None、読み取り失敗・不正 UTF-8・上限超過は異常停止 |

### std.os.env

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `get(np: Addr, nl: Int) -> Addr` | なし | Addr | 環境変数 np..np+nl の値を文字列にして返す。無ければ空番地。起動の処理が書いた ENVP を読む |
| fn | `lookup(envp: Addr, np: Addr, nl: Int) -> Addr` | なし | Addr | envp の配列から名前 np..np+nl の最初の一致の値を、文字列（不正な UTF-8 は U+FFFD）にして返す。無ければ空番地 |

### std.os.fs

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `Dir` { fd: Int, dir_path: Path, buf: Addr } |  |  |  |
| struct | `DirEntry` { ent_name: String, ent_is_dir: Bool, ent_is_file: Bool, ent_is_symlink: Bool } |  |  |  |
| struct | `File` { fd: Int, file_path: Path, append_mode: Bool } |  |  |  |
| struct | `OpenOptions` { opt_read: Bool, opt_write: Bool, opt_create: Bool, opt_create_new: Bool, opt_truncate: Bool, opt_append: Bool, opt_follow_symlinks: Bool } |  |  |  |
| method | `Dir.close(self: Dir) -> Result<Unit, IoError>` | fs |  | ディレクトリハンドルを明示的に閉じる。破棄フックでの二重 close を防止する |
| method | `Dir.create_file(self: &Dir, subpath: &Path) -> Result<File, IoError>` | fs |  | ディレクトリ起点で排他的にファイルを作成する |
| method | `Dir.file_mode(self: &Dir, subpath: &Path) -> Result<Int, IoError>` | fs |  | ディレクトリ起点の相対パスでファイルのモードを取得する（ADR 0049 決定 7） |
| method | `Dir.open(p: &Path) -> Result<Dir, IoError>` | fs |  | ディレクトリを開いて Dir ハンドルを得る（中間および末尾の symlink 追従は拒否） |
| method | `Dir.open_file(self: &Dir, subpath: &Path, options: &OpenOptions) -> Result<File, IoError>` | fs |  | ディレクトリ起点の相対パスでファイルを開く（中間 symlink および .. 脱出は拒否） |
| method | `Dir.read_entries(self: &Dir, max_entries: Int) -> Result<List<DirEntry>, IoError>` | fs |  | ディレクトリのエントリを最大 max_entries 件（上限 1024）列挙する |
| method | `Dir.read_link(self: &Dir, subpath: &Path, max_len: Int) -> Result<Bytes, IoError>` | fs |  | ディレクトリ起点の相対パスで symlink のリンク文字列をバイト列として上限付きで読む（リンク先は辿らず、中間 symlink と .. 脱出は拒否。通常ファイル・ディレクトリ等の非 symlink は InvalidInput、上限超過は LimitExceeded。ADR 0049） |
| method | `Dir.remove_file(self: &Dir, subpath: &Path) -> Result<Unit, IoError>` | fs |  | ディレクトリ起点の相対パスでファイルを削除する（中間 symlink は拒否） |
| method | `Dir.set_file_mode(self: &Dir, subpath: &Path, mode: Int) -> Result<Unit, IoError>` | fs |  | ディレクトリ起点の相対パスでファイルのモードを設定する（ADR 0049 決定 7） |
| method | `Dir.sync(self: &Dir) -> Result<Unit, IoError>` | fs |  | ディレクトリのエントリ（作成・削除・rename）を永続媒体へ同期する（ディレクトリ fd への fsync。ADR 0049 決定 4.2） |
| method | `DirEntry.is_dir(self: &DirEntry) -> Bool` | なし |  | エントリがディレクトリか判定する |
| method | `DirEntry.is_file(self: &DirEntry) -> Bool` | なし |  | エントリが通常ファイルか判定する |
| method | `DirEntry.is_symlink(self: &DirEntry) -> Bool` | なし |  | エントリがシンボリックリンクか判定する |
| method | `DirEntry.name(self: &DirEntry) -> String` | なし |  | エントリの名前を返す |
| method | `File.byte_len(self: &File) -> Result<Int, IoError>` | fs |  | 開いているファイルの現在のバイト長（st_size）を取得する。ディレクトリは IsADirectory、通常ファイル以外は InvalidInput（ADR 0049 決定 8） |
| method | `File.close(self: File) -> Result<Unit, IoError>` | fs |  | ファイルを明示的に閉じる。破棄フックでの二重 close を防止する |
| method | `File.mode(self: &File) -> Result<Int, IoError>` | fs |  | 既存ファイルの権限ビット（0o000〜0o777）を取得する。ディレクトリは IsADirectory、通常ファイル以外は InvalidInput（ADR 0049 決定 7） |
| method | `File.mtime(self: &File) -> Result<Int, IoError>` | fs |  | 開いているファイルの最終更新時刻（st_mtime）を Unix 秒で取得する。ディレクトリは IsADirectory、通常ファイル以外は InvalidInput（ADR 0049 決定 8） |
| method | `File.read(self: &mut File, buf: &mut Bytes) -> Result<Int, IoError>` | fs |  | ストリーム読み込み。実際の処理長を返す |
| method | `File.read_at(self: &File, buf: &mut Bytes, offset: Int) -> Result<Int, IoError>` | fs |  | 位置指定読み込み。実際の処理長を返す |
| method | `File.read_exact_at(self: &File, buf: &mut Bytes, offset: Int) -> Result<Unit, IoError>` | fs |  | 位置指定読み込み。完全充足しEOF/進捗なしをOtherで返す |
| method | `File.set_mode(self: &File, mode: Int) -> Result<Unit, IoError>` | fs |  | 既存ファイルの権限ビットを設定する。0o000〜0o777 のみ受け付け、ディレクトリは IsADirectory、通常ファイル以外は InvalidInput（ADR 0049 決定 7） |
| method | `File.sync_all(self: &File) -> Result<Unit, IoError>` | fs |  | ファイルのデータとメタデータを永続媒体へ同期する（fsync）。成功するまで持続性を名乗らない（close の成功は持続性ではない。ADR 0049 決定 4.2） |
| method | `File.sync_data(self: &File) -> Result<Unit, IoError>` | fs |  | ファイルのデータを永続媒体へ同期する（fdatasync）。ファイル長が変わる更新ではメタデータも必要な範囲で同期される（ADR 0049 決定 4.2） |
| method | `File.try_lock_exclusive(self: &File) -> Result<Bool, IoError>` | fs |  | 非ブロッキング排他ロック（LOCK_EX\|LOCK_NB）を取得する。成功は Ok(true)、競合中は Ok(false) |
| method | `File.try_lock_shared(self: &File) -> Result<Bool, IoError>` | fs |  | 非ブロッキング共有ロック（LOCK_SH\|LOCK_NB）を取得する。成功は Ok(true)、競合中は Ok(false) |
| method | `File.unlock(self: &File) -> Result<Unit, IoError>` | fs |  | ロックを明示的に解除する（LOCK_UN） |
| method | `File.write(self: &mut File, buf: &Bytes) -> Result<Int, IoError>` | fs |  | ストリーム書き込み。実際の処理長を返す |
| method | `File.write_all(self: &mut File, buf: &Bytes) -> Result<Unit, IoError>` | fs |  | ストリーム書き込み。完全充足しEOF/進捗なしをOtherで返す |
| method | `File.write_all_at(self: &File, buf: &Bytes, offset: Int) -> Result<Unit, IoError>` | fs |  | 位置指定書き込み。完全充足しEOF/進捗なしをOtherで返す |
| method | `File.write_at(self: &File, buf: &Bytes, offset: Int) -> Result<Int, IoError>` | fs |  | 位置指定書き込み。実際の処理長を返す |
| method | `OpenOptions.append(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | 末尾追記を設定する |
| method | `OpenOptions.create(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | ファイル作成を設定する |
| method | `OpenOptions.create_new(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | 排他的ファイル作成を設定する |
| method | `OpenOptions.follow_symlinks(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | symlink 追従可否を設定する（既定: false） |
| method | `OpenOptions.new() -> OpenOptions` | なし |  | 既定のオープン設定（読み取りのみ、symlink追従なし）を作る |
| method | `OpenOptions.open(self: &OpenOptions, p: &Path) -> Result<File, IoError>` | fs |  | 設定に従ってファイルを開く（symlink 追従無効時は中間 symlink も拒否） |
| method | `OpenOptions.read(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | 読み取り可否を設定する |
| method | `OpenOptions.truncate(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | 切り詰めを設定する |
| method | `OpenOptions.write(self: OpenOptions, val: Bool) -> OpenOptions` | なし |  | 書き込み可否を設定する |
| fn | `create_dir(p: &Path) -> Result<Unit, IoError>` | fs |  | ディレクトリを作成する（既定モード 0o777） |
| fn | `create_dir_all(p: &Path) -> Result<Unit, IoError>` | fs |  | ディレクトリとその親を再帰的に作成する |
| fn | `open_dir(p: &Path) -> Result<Dir, IoError>` | fs |  | ディレクトリを開いて Dir ハンドルを得る |
| fn | `open_options() -> OpenOptions` | なし |  | 既定の OpenOptions を作る |
| fn | `read(pp: Addr, pl: Int, kind: Addr) -> Addr` | fs | Addr | path のファイルを全部読んで文字列にする。失敗なら空番地を返し、kind に IoError の腕の番号を書く。UTF-8 でなければ Other |
| fn | `read_bytes(pp: Addr, pl: Int, max: Int, kind: Addr) -> Addr` | fs | Addr | 上限付きで通常ファイルを読み、EOFとclose成功後だけ所有Bytesを返す。失敗は空番地 |
| fn | `remove_dir(p: &Path) -> Result<Unit, IoError>` | fs |  | ディレクトリを削除する（空でない場合は失敗） |
| fn | `remove_file(p: &Path) -> Result<Unit, IoError>` | fs |  | ファイルを削除する |
| fn | `rename(from: &Path, to: &Path) -> Result<Unit, IoError>` | fs |  | 同一ファイルシステム内で from を to へ原子的に置換する（renameat）。to が既にあれば欠落区間なしに置き換わる。異なるファイルシステムは NotSameFileSystem で即座に失敗し、コピーして消す代替は行わない（ADR 0049 決定 4.3） |
| fn | `write(pp: Addr, pl: Int, dp: Addr, dl: Int, kind: Addr) -> Int` | fs | Addr | path のファイルを作る（あれば切り詰める）。data の dl バイトを全部書く。成功は 0、失敗は 1 で kind に IoError の腕の番号を書く |
| fn | `write_bytes(pp: Addr, pl: Int, dp: Addr, dl: Int, max: Int, kind: Addr) -> Int` | fs | Addr | 借用Bytesを通常ファイルへ全量書き、close成功でのみ0を返す。失敗1、途中出力は残す |

### std.os.io

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `io_cancel(s: Int, token: Int) -> Int` | なし |  | token の登録（記述子は epoll から外す）・期限・取り出していない完了を外す。外した数を返す |
| fn | `io_count(s: Int, which: Int) -> Int` | なし |  | 数を返す（0 期限の数・1 記述子の登録の数・2 取り出していない完了の数・3 epoll の記述子・4 eventfd） |
| fn | `io_forget_fd(s: Int, fd: Int) -> Int` | なし |  | 記述子 fd の登録を外す（記述子を閉じる前に呼ぶ）。外したら 1、登録がなければ 0 |
| fn | `io_free(s: Int)` | なし |  | I/O の状態を返す（記述子を閉じ、ヒープ・登録の表・完了の列・受け取り領域を返す） |
| fn | `io_loop(s: Int)` | なし |  | I/O スレッドの本体。io_stop が呼ばれるまで epoll_wait を回し、準備完了と届いた期限を完了の列へ積む |
| fn | `io_new() -> Int` | なし |  | I/O の状態を作る（epoll と eventfd を作り、eventfd を epoll に結ぶ）。失敗なら 0 |
| fn | `io_now() -> Int` | なし |  | 実時間の単調な時計（ナノ秒）。決定的モードの仮想の時計とは別 |
| fn | `io_set_hook(s: Int, hook: Int)` | なし |  | 完了を列に積んだら、この番地の語（8 バイト整列の futex 語）に 1 を足して眠っている全員を起こす（結線。ADR 0031 決定 2）。0 で解除 |
| fn | `io_sleep(s: Int, ms: Int, token: Int) -> Int` | なし |  | いまから ms ミリ秒後に token を起こす期限を足し、その期限を返す |
| fn | `io_sleep_until(s: Int, deadline: Int, token: Int)` | なし |  | 実時間の時刻 deadline（io_now の単位）に token を完了の列へ積む期限を足す。最も近い期限になるなら I/O スレッドを起こす |
| fn | `io_stop(s: Int)` | なし |  | I/O スレッドと io_take_wait に停止を知らせる（その後 I/O スレッドを join し、io_free を呼ぶ） |
| fn | `io_take(s: Int, out: Int) -> Int` | なし |  | 完了の列の先頭を out（4 語: トークン・種類 1=記述子 2=期限・値 = 準備完了の印・時刻）に書いて外す。待たない。なければ 0、あれば 1 |
| fn | `io_take_wait(s: Int, out: Int) -> Int` | なし |  | 完了が来るまで futex で眠り、先頭を out に書いて外す。io_stop の後で列が空なら 0、取れたら 1 |
| fn | `io_wait_fd(s: Int, fd: Int, events: Int, token: Int) -> Int` | なし |  | 記述子 fd が events（EPOLLIN=1・EPOLLOUT=4）の準備完了になったら、token を完了の列に 1 度だけ積む（EPOLLONESHOT）。登録し直しもこれで行う。成功は 0、失敗は負の errno |
| fn | `shutdown_block() -> Int` | なし |  | SIGTERM と SIGINT をブロックし、変更前の二つのビットか負の errno を返す |
| fn | `shutdown_close(fd: Int)` | なし |  | shutdown_open が返した fd を閉じる |
| fn | `shutdown_open() -> Int` | net.server |  | SIGTERM と SIGINT のみを受ける非ブロッキング close-on-exec の signalfd を作る |
| fn | `shutdown_prepare() -> Int` | なし |  | 終了合図を使うプログラムだけ、ワーカー起動前に主スレッドでマスクを準備する |
| fn | `shutdown_read(fd: Int) -> Int` | net.server |  | 終了の合図を一つ読み、SIGTERM(15)・SIGINT(2) または負の errno を返す |
| fn | `shutdown_restore(previous: Int) -> Int` | なし |  | shutdown_block が変更した二つのシグナルだけを元に戻す |
| fn | `shutdown_seal()` | なし |  | ワーカー生成前に終了合図の新規設定を封じる |

### std.os.net

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| enum | `NetError` { AddrInUse, PermissionDenied, Closed, Other } |  |  |  |
| struct | `ShutdownSignal` { fd: Int } |  |  |  |
| struct | `TcpClient` { fd: Int } |  |  |  |
| struct | `TcpListener` { fd: Int } |  |  |  |
| struct | `TcpStream` { fd: Int } |  |  |  |
| struct | `UdpClient` { fd: Int } |  |  |  |
| enum | `UdpReceiveError` { DatagramTooLarge, AddrInUse, PermissionDenied, Closed, Other } |  |  |  |
| struct | `UdpSocket` { fd: Int } |  |  |  |
| method | `ShutdownSignal.wait(self: &ShutdownSignal) -> Result<Unit, NetError>` | net.server, task.suspend |  | SIGTERM/INT の到着まで通常の fd として待つ |
| method | `TcpClient.read(self: &mut TcpClient, max: Int) -> Result<Bytes, NetError>` | net.client, task.suspend |  | 1 バイト以上読めるか、相手が書き込みを終えるまで中断して、最大 max バイトを返す。空の Bytes は相手の終了（EOF） |
| method | `TcpClient.write_all(self: &mut TcpClient, data: &Bytes) -> Result<Unit, NetError>` | net.client, task.suspend |  | data を全部書き終えるまで繰り返す。書けないときは中断する。戻るのは全部をカーネルに渡したとき |
| method | `TcpListener.accept(self: &TcpListener) -> Result<TcpStream, NetError>` | net.server, task.suspend |  | 接続を 1 つ受け付ける。来るまで中断する。得た TcpStream も非ブロッキング |
| method | `TcpListener.local_port(self: &TcpListener) -> Int` | net.server |  | 実際の待ち受けの番号を返す（port に 0 を渡したときに要る）。読めなければ 0 |
| method | `TcpStream.local_addr(self: &TcpStream) -> Result<(String, Int), NetError>` | net.server |  | 接続自身のローカルアドレス（数値表記の文字列）とポート番号を返す（getsockname） |
| method | `TcpStream.peer_addr(self: &TcpStream) -> Result<(String, Int), NetError>` | net.server |  | 接続相手のアドレス（数値表記の文字列）とポート番号を返す（getpeername） |
| method | `TcpStream.read(self: &TcpStream, max: Int) -> Result<Bytes, NetError>` | net.server, task.suspend |  | 1 バイト以上読めるか、相手が書き込みを終えるまで中断して、最大 max バイトを返す。空の Bytes は相手の終了（EOF） |
| method | `TcpStream.shutdown(self: &TcpStream) -> Result<Unit, NetError>` | net.server |  | 書き込み側を閉じる（SHUT_WR）。読み込み側は開いたまま |
| method | `TcpStream.write_all(self: &TcpStream, data: &Bytes) -> Result<Unit, NetError>` | net.server, task.suspend |  | data を全部書き終えるまで繰り返す。書けないときは中断する。戻るのは全部をカーネルに渡したとき |
| method | `UdpClient.local_port(self: &UdpClient) -> Int` | net.client |  | bind した番号を返す（getsockname）。bind 後は変わらない |
| method | `UdpClient.recv_from(self: &mut UdpClient, max: Int) -> Result<(Bytes, String, Int), UdpReceiveError>` | net.client, task.suspend |  | 1 データグラムを受ける（ペイロード、送信元アドレス、送信元ポート）。来るまで中断する。max を超えるものは全体を消費して DatagramTooLarge（断片は渡さない） |
| method | `UdpClient.send_to(self: &mut UdpClient, data: &Bytes, host: &String, port: Int) -> Result<Unit, NetError>` | net.client, task.suspend |  | data を 1 データグラムとして host（IPv4 数値）の port へ送る。成功は OS が全体を受け付けたこと（配送は保証しない）。EAGAIN は書き込み可能まで待ってやり直す |
| method | `UdpSocket.local_port(self: &UdpSocket) -> Int` | net.server |  | bind した番号を返す（getsockname）。bind 後は変わらない |
| method | `UdpSocket.recv_from(self: &mut UdpSocket, max: Int) -> Result<(Bytes, String, Int), UdpReceiveError>` | net.server, task.suspend |  | 1 データグラムを受ける（ペイロード、送信元アドレス、送信元ポート）。来るまで中断する。max を超えるものは全体を消費して DatagramTooLarge（断片は渡さない） |
| method | `UdpSocket.send_to(self: &mut UdpSocket, data: &Bytes, host: &String, port: Int) -> Result<Unit, NetError>` | net.server, task.suspend |  | data を 1 データグラムとして host（IPv4 数値）の port へ送る。成功は OS が全体を受け付けたこと（配送は保証しない）。EAGAIN は書き込み可能まで待ってやり直す |
| fn | `close_fd(fd: Int)` | net.server |  | fd を閉じる（close。失敗は捨てる）。TcpListener・TcpStream・TcpClient の破棄からだけ呼ぶ（ネイティブの破棄の関数が呼ぶ） |
| fn | `connect(host: &String, port: Int) -> Result<TcpClient, NetError>` | net.client, task.suspend |  | 数値 IPv4 または IPv6 へ非ブロッキング接続する。writable だけを成功とせず SO_ERROR を検査する。DNS と自動再試行は行わない |
| fn | `listen(host: &String, port: Int, backlog: Int) -> Result<TcpListener, NetError>` | net.server |  | host（IPv4 または IPv6 の数値表記）と port で TCP の待ち受けを始める。port が 0 なら空いている番号を選ぶ |
| fn | `shutdown_signal() -> Result<ShutdownSignal, NetError>` | net.server |  | 終了の合図 SIGTERM/INT を受ける所有 fd を作る（マスクはワーカー起動前に準備される） |
| fn | `udp_bind(host: &String, port: Int) -> Result<UdpSocket, NetError>` | net.server |  | host（IPv4 の数値表記）と port で UDP ソケットを bind する。port が 0 なら OS が空き番号を選ぶ。DNS は引かない |
| fn | `udp_open() -> Result<UdpClient, NetError>` | net.client |  | IPv4 のワイルドカードのポート 0 に bind した UDP ソケットを作る（OS が番号を選ぶ） |

### std.os.process

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `EnvPair` { name: String, value: String } |  |  |  |
| enum | `ProcessError` { NotAllowed, BadArgument, Busy, Timeout, OutputTooLarge, Signaled(Int, Bool), SpawnFailed } |  |  |  |
| struct | `ProcessOutput` { code: Int, stdout: Bytes, stderr: Bytes, descendants_killed: Bool } |  |  |  |
| struct | `RunOptions` { cwd: String, env: List<EnvPair>, timeout_ms: Int, max_output: Int } |  |  |  |
| fn | `run(program: &String, args: &List<String>, opts: &RunOptions) -> Result<ProcessOutput, ProcessError>` | process |  | 許可された実行ファイルを、シェルなし・空の環境・明示した作業ディレクトリで起動し、終了まで待って結果を返す（ADR 0088・0089） |

### std.os.random

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `bytes(len: Int) -> Option<Bytes>` | random |  | getrandom で len バイトを全部取得する。部分読みと EINTR を処理し、失敗なら None。SCRAM nonce の 24 バイトもこの入口で取得する |

### std.os.sched

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `blocked() -> Int` | なし |  | 排他の下で blocked を行う |
| fn | `cancel_next() -> Int` | なし |  | 排他の下で cancel_next を行う |
| fn | `chan_new() -> Int` | なし |  | 排他の下で chan_new を行う |
| fn | `chan_recv(id: Int) -> Int` | なし |  | 排他の下で chan_recv を行う |
| fn | `chan_send(id: Int, v: Int, dropfn: Int)` | なし |  | 排他の下で chan_send を行う |
| fn | `collect_garbage()` | なし |  | 排他の下で collect_garbage を行う |
| fn | `deadlock_root() -> Int` | なし |  | 排他の下で deadlock_root を行う |
| fn | `defer_drop(v: Int, dropfn: Int)` | なし |  | 排他の下で defer_drop を行う |
| fn | `fail(code: Int)` | なし |  | 最初の停止を記録し、ワーカー全員に知らせる。失敗した枠は生成コードが破棄済み |
| fn | `finish_task(v: Int) -> Int` | なし |  | 排他の下で finish_task を行う |
| fn | `garbage_free(n: Int)` | なし |  | 排他の下で garbage_free を行う |
| fn | `garbage_pop() -> Int` | なし |  | 排他の下で garbage_pop を行う |
| fn | `group_cancel_next(gid: Int) -> Int` | なし |  | 排他の下で group_cancel_next を行う |
| fn | `group_closed(gid: Int) -> Int` | なし |  | 排他の下で group_closed を行う |
| fn | `has_resume() -> Int` | なし |  | 排他の下で has_resume を行う |
| fn | `idle() -> Int` | なし |  | 排他の下で idle を行う |
| fn | `io_main(io: Int)` | なし |  | I/O スレッドの本体（生成コードのスレッドの入口が、引数が空でないときに呼ぶ）。io_stop まで epoll_wait を回す |
| fn | `io_wait(fd: Int, events: Int) -> Int` | なし |  | io.wait_fd: 現在のタスクを fd の準備完了まで待たせる。ブロックしたら 0（起床の値が準備のできたイベントの印）、登録の失敗はブロックせず負の errno |
| fn | `lock_acquire(id: Int) -> Int` | なし |  | 排他の下で lock_acquire を行う |
| fn | `lock_new(v: Int, dropfn: Int) -> Int` | なし |  | 排他の下で lock_new を行う |
| fn | `lock_release(l: Int)` | なし |  | 排他の下で lock_release を行う |
| fn | `next_task() -> Int` | なし |  | 排他の下で next_task を行う |
| fn | `note_yield(fp: Int)` | なし |  | 排他の下で note_yield を行う |
| fn | `op_dead() -> Int` | なし |  | 直前の通信路・Lock の操作が回収済みに当たったか（1 / 0）。読むと印を消す（ワーカー専用の語） |
| fn | `release()` | なし |  | 全ワーカー合流後、主スレッドが状態を返す |
| fn | `reserve(gid: Int) -> Int` | なし |  | 排他の下で reserve を行う |
| fn | `root_abort(code: Int) -> Int` | なし |  | 排他の下で root_abort を行う |
| fn | `root_abort_end(r: Int) -> Int` | なし |  | 排他の下で root_abort_end を行う |
| fn | `root_cancel_next(r: Int) -> Int` | なし |  | 排他の下で root_cancel_next を行う |
| fn | `root_done() -> Int` | なし |  | 排他の下で root_done を行う |
| fn | `root_launch(r: Int, frame: Int, retdrop: Int)` | なし |  | 排他の下で root_launch を行う |
| fn | `root_new(gid: Int, conn: Int, conndrop: Int, oa: Int, oadrop: Int) -> Int` | なし |  | 排他の下で root_new を行う |
| fn | `root_result() -> Int` | なし |  | 排他の下で root_result を行う |
| fn | `roots_begin(limit: Int, grace: Int) -> Int` | なし |  | 排他の下で roots_begin を行う |
| fn | `roots_end(gid: Int) -> Int` | なし |  | 排他の下で roots_end を行う |
| fn | `scope_begin() -> Int` | なし |  | 排他の下で scope_begin を行う |
| fn | `scope_cancel_next(sid: Int) -> Int` | なし |  | 排他の下で scope_cancel_next を行う |
| fn | `scope_end(sid: Int) -> Int` | なし |  | 排他の下で scope_end を行う |
| fn | `select_begin(mode: Int) -> Int` | なし |  | 選択する範囲を作る |
| fn | `select_discard(sid: Int)` | なし |  | all_ok が蓄えた成功値を入力順の逆に捨てる |
| fn | `select_done(sid: Int) -> Int` | なし |  | all_ok が全成功済みかを返す（取り消された親の再開で結果を構成するため） |
| fn | `select_finish(sid: Int)` | なし |  | 敗者の巻き戻しが終わってから選択の待ち手を起こす |
| fn | `select_result(sid: Int, index: Int) -> Int` | なし |  | 入力順 index の成功した子の結果の所有権を渡す |
| fn | `select_wait(sid: Int) -> Int` | なし |  | 最初の完了または全成功を待つ。選択した子の番号 + 1、全成功なら 0 |
| fn | `sleep(ms: Int)` | なし |  | 排他の下で sleep を行う |
| fn | `slot_release(gid: Int)` | なし |  | 排他の下で、起動せずに捨てた RootSlot のスロットを返す |
| fn | `start(frame: Int, retdrop: Int) -> Int` | なし |  | 排他の下で start を行う |
| fn | `step_end()` | なし |  | 枠の保存・破棄・指紋の計算が終わってから、他のワーカーへの受け渡しを許す |
| fn | `stopped() -> Int` | なし |  | 停止の符号、または正常完了なら -1 を返す。実行中は 0 |
| fn | `take_resume() -> Int` | なし |  | 排他の下で take_resume を行う |
| fn | `task_join(tid: Int) -> Int` | なし |  | 排他の下で join を行う |
| fn | `task_spawn(sid: Int, frame: Int, retdrop: Int) -> Int` | なし |  | 排他の下で spawn を行う |
| fn | `timeout_wait(tid: Int, ms: Int) -> Int` | なし |  | task.timeout: 排他の下で timeout_wait を行う |
| fn | `tmo_cancel_next(sid: Int) -> Int` | なし |  | 排他の下で tmo_cancel_next を行う |
| fn | `tmo_fired() -> Int` | なし |  | 排他の下で tmo_fired を行う |
| fn | `workers_join()` | なし |  | 全ワーカーが実行の輪を離れてからハンドルを回収する。共有状態の解放はこの後だけ |
| fn | `workers_start()` | なし |  | 主スレッドを含めて指定数のワーカーを起こす。作成失敗は exit_group(70) |
| fn | `yield_plain()` | なし |  | 排他の下で yield_plain を行う |
| fn | `yield_val(v: Int)` | なし |  | 排他の下で yield_val を行う |
| fn | `yielded() -> Int` | なし |  | 排他の下で yielded を行う |

### std.os.thread

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| fn | `join(h: Addr)` | なし | Addr | スレッドが終わるのを待ち、そのスタックとハンドルを返す |
| fn | `spawn(arg: Addr) -> Addr` | なし | Addr | 新しいスレッドを作り、body(arg) を実行させる。ハンドルを返す。失敗なら空番地 |
| fn | `thread_main(h: Addr)` | なし | Addr | 新しいスレッドの入口（生成コードの sigil_thread_entry が呼ぶ）。body(引数) を実行して戻る |

### std.pg

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| enum | `PgBackend` { RowDescription(List<PgColumn>), DataRow(List<Option<PgValue>>), CommandComplete(String), ErrorResponse(String), NoticeResponse, ParameterStatus(String, String), BackendKeyData, ReadyForQuery(Int), ParseComplete, BindComplete, NoData, EmptyQueryResponse } |  |  |  |
| struct | `PgBudget` { wire: Int, rows: Int, max_wire: Int, max_rows: Int } |  |  |  |
| struct | `PgColumn` { name: String, oid: Int } |  |  |  |
| struct | `PgConfig` { host: String, port: Int, user: String, database: String, password: Secret } |  |  |  |
| struct | `PgConn` { stream: Option<TcpClient>, ready_status: Int } |  |  |  |
| struct | `PgConnectLimits` { timeout_ms: Int } |  |  |  |
| struct | `PgDecoder` { data: Bytes, failed: Bool, max: Int } |  |  |  |
| enum | `PgError` { UnsupportedCredential, SqlState(String), OutcomeUnknown, Authentication, Connection, Timeout, Protocol, LimitExceeded, TypeMismatch, UnsupportedType, LockBroken } |  |  |  |
| struct | `PgFrame` { tag: Int, body: Bytes } |  |  |  |
| struct | `PgIdle` { slot0: Option<PgPooled>, slot1: Option<PgPooled>, slot2: Option<PgPooled>, slot3: Option<PgPooled>, slot4: Option<PgPooled>, slot5: Option<PgPooled>, slot6: Option<PgPooled>, slot7: Option<PgPooled>, slot8: Option<PgPooled>, slot9: Option<PgPooled>, slot10: Option<PgPooled>, slot11: Option<PgPooled>, slot12: Option<PgPooled>, slot13: Option<PgPooled>, slot14: Option<PgPooled>, slot15: Option<PgPooled> } |  |  |  |
| struct | `PgLease` { held: Option<PgPooled>, pool: PgPool } |  |  |  |
| struct | `PgParam` { oid: Int, value: Option<PgValue> } |  |  |  |
| struct | `PgPool` { config: Lock<PgConfig>, idle: SyncShared<Lock<PgIdle>>, connections: Capacity, waiters: Capacity, connect_ms: Int, query_ms: Int, cleanup_ms: Int, acquire_ms: Int } |  |  |  |
| struct | `PgPoolLimits` { connections: Int, waiters: Int, connect_ms: Int, query_ms: Int, cleanup_ms: Int, acquire_ms: Int } |  |  |  |
| struct | `PgPooled` { conn: PgConn, permit: CapacityPermit } |  |  |  |
| enum | `PgProgress` { NeedMore(Int), Done(PgFrame, Int) } |  |  |  |
| struct | `PgQueryLimits` { timeout_ms: Int, max_wire: Int, max_rows: Int } |  |  |  |
| struct | `PgResult` { result_cols: List<PgColumn>, result_rows: List<List<Option<PgValue>>>, command_tag: String, ready_status: Int } |  |  |  |
| enum | `PgValue` { Boolean(Bool), Integer(Int), Text(String), Binary(Bytes) } |  |  |  |
| method | `PgBudget.accept(self: &mut PgBudget, f: &PgFrame) -> Result<Bool, PgError>` | なし |  | 上限と形式を検査する |
| method | `PgColumn.column_name(self: &PgColumn) -> String` | なし |  | 列名を写す |
| method | `PgColumn.type_oid(self: &PgColumn) -> Int` | なし |  | 列のOIDを読む |
| method | `PgConn.is_closed(self: &PgConn) -> Bool` | なし |  | 同期不明や期限切れで破棄された接続を識別する |
| method | `PgConn.query(self: &mut PgConn, sql: &String, params: &List<PgParam>, limits: &PgQueryLimits) -> Result<PgResult, PgError>` | clock, net.client, task.spawn, task.suspend |  | 単一文を期限内に実行し同期できた接続だけを保持する |
| method | `PgConnectLimits.with_timeout(self: PgConnectLimits, ms: Int) -> Result<PgConnectLimits, PgError>` | なし |  | 期限を10秒以下に狭める |
| method | `PgDecoder.feed(self: &mut PgDecoder, input: &Bytes) -> Result<PgProgress, PgError>` | なし |  | 上限と形式を検査する |
| method | `PgDecoder.finish(self: &mut PgDecoder) -> Result<Bool, PgError>` | なし |  | 上限と形式を検査する |
| method | `PgLease.query(self: &mut PgLease, sql: &String, params: &List<PgParam>, limits: &PgQueryLimits) -> Result<PgResult, PgError>` | clock, net.client, task.spawn, task.suspend |  | leaseの接続を操作の子へ移し取消では接続と容量を一緒に捨てる |
| method | `PgLease.release(self: PgLease) -> Result<Bool, PgError>` | clock, net.client, task |  | 正常な明示返却だけを期限付き清掃しidleへ戻す |
| method | `PgPool.acquire(self: &PgPool) -> Result<PgLease, PgError>` | clock, net.client, random, task |  | 期限内に排他所有する接続を一つだけ借り出す |
| method | `PgPool.clone(self: &PgPool) -> PgPool` | なし |  | 同じ接続保管庫と容量を参照するプールの持ち手を作る |
| method | `PgPoolLimits.max_result_wire(self: &PgPoolLimits) -> Int` | なし |  | 全接続の一回の結果wire保持上限を値で返す |
| method | `PgPoolLimits.with_capacity(self: PgPoolLimits, connections: Int, waiters: Int) -> Result<PgPoolLimits, PgError>` | なし |  | 接続と待機の容量をADRの上限以下へ狭める |
| method | `PgPoolLimits.with_timeouts(self: PgPoolLimits, connect_ms: Int, query_ms: Int, cleanup_ms: Int, acquire_ms: Int) -> Result<PgPoolLimits, PgError>` | なし |  | 接続と操作と清掃と借出の期限を最大値以下へ狭める |
| method | `PgQueryLimits.with_result_bounds(self: PgQueryLimits, wire: Int, rows: Int) -> Result<PgQueryLimits, PgError>` | なし |  | 結果の累積wireと行数の上限を狭める |
| method | `PgQueryLimits.with_timeout(self: PgQueryLimits, ms: Int) -> Result<PgQueryLimits, PgError>` | なし |  | 一操作の期限を30秒以下に狭める |
| method | `PgResult.column(self: &PgResult, index: Int) -> Option<&PgColumn>` | なし |  | 列情報を借用して返す |
| method | `PgResult.columns(self: &PgResult) -> Int` | なし |  | 列数を返す |
| method | `PgResult.command(self: &PgResult) -> String` | なし |  | 完了タグを返す |
| method | `PgResult.row(self: &PgResult, index: Int) -> Option<&List<Option<PgValue>>>` | なし |  | 行を借用して返す |
| method | `PgResult.rows(self: &PgResult) -> Int` | なし |  | 行数を返す |
| method | `PgResult.status(self: &PgResult) -> Int` | なし |  | 同期時のトランザクション状態を返す |
| fn | `backend(f: &PgFrame, cols: &List<PgColumn>) -> Result<PgBackend, PgError>` | なし |  | 上限と形式を検査する |
| fn | `bind(params: &List<PgParam>, max: Int) -> Result<Bytes, PgError>` | なし |  | 上限と形式を検査する |
| fn | `budget(max_wire: Int, max_rows: Int) -> Result<PgBudget, PgError>` | なし |  | 上限と形式を検査する |
| fn | `config(host: String, port: Int, user: String, database: String, password: Secret) -> Result<PgConfig, PgError>` | なし |  | 接続前に資格情報と設定を検査する |
| fn | `connect(config: PgConfig, limits: &PgConnectLimits) -> Result<PgConn, PgError>` | clock, net.client, random, task.spawn, task.suspend |  | SCRAMとStartupを期限内に完了しidle接続を返す |
| fn | `decode_value(oid: Int, data: &Bytes) -> Result<PgValue, PgError>` | なし |  | 上限と形式を検査する |
| fn | `decoder(max: Int) -> Result<PgDecoder, PgError>` | なし |  | 上限と形式を検査する |
| fn | `default_connect_limits() -> PgConnectLimits` | なし |  | 認証全体の上限を10秒にする |
| fn | `default_pool_limits() -> PgPoolLimits` | なし |  | プール16接続と64待機および各期限の最大値を選ぶ |
| fn | `default_query_limits() -> PgQueryLimits` | なし |  | 一操作30秒と結果の固定上限を選ぶ |
| fn | `describe(max: Int) -> Result<Bytes, PgError>` | なし |  | 上限と形式を検査する |
| fn | `encode_value(p: &PgParam) -> Result<Option<Bytes>, PgError>` | なし |  | 上限と形式を検査する |
| fn | `execute(max: Int) -> Result<Bytes, PgError>` | なし |  | 上限と形式を検査する |
| fn | `frame(tag: Int, body: Bytes, max: Int) -> Result<Bytes, PgError>` | なし |  | 上限と形式を検査する |
| fn | `param(oid: Int, value: Option<PgValue>) -> Result<PgParam, PgError>` | なし |  | 上限と形式を検査する |
| fn | `parse(sql: &String, params: &List<PgParam>, max: Int) -> Result<Bytes, PgError>` | なし |  | 上限と形式を検査する |
| fn | `pool(config: PgConfig, limits: &PgPoolLimits) -> Result<PgPool, PgError>` | なし |  | 明示上限の未接続プールを作る |
| fn | `sync(max: Int) -> Result<Bytes, PgError>` | なし |  | 上限と形式を検査する |

### std.pg_scram

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| enum | `ScramError` { Protocol, LimitExceeded, UnsupportedCredential } |  |  |  |
| struct | `ScramReply` { message: Bytes, signature: Secret } |  |  |  |
| fn | `credential(password: &Bytes) -> Bool` | なし |  | SCRAM の形式と上限を検査して認証する |
| fn | `ct_base64(data: &Bytes) -> Bytes` | なし |  | SCRAM の形式と上限を検査して認証する |
| fn | `ct_proof(key: &Bytes, signature: &Bytes) -> Bytes` | なし |  | SCRAM の形式と上限を検査して認証する |
| fn | `ct_signature(signature: &Bytes, expected: &Bytes) -> Bool` | なし |  | SCRAM の形式と上限を検査して認証する |
| fn | `first(nonce: &Bytes) -> Result<Bytes, ScramError>` | なし |  | SCRAM の形式と上限を検査して認証する |
| fn | `respond(password: &Secret, nonce: &Bytes, server_first: &Bytes) -> Result<ScramReply, ScramError>` | task.suspend |  | SCRAM の形式と上限を検査して認証する |
| fn | `respond_text(password: &Secret, nonce: &Bytes, server_first: &Bytes) -> Result<ScramReply, ScramError>` | task.suspend |  | SCRAM の形式と上限を検査して認証する |
| fn | `verify(signature: &Secret, server_final: &Bytes) -> Result<Bool, ScramError>` | なし |  | SCRAM の形式と上限を検査して認証する |

### std.web

| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |
|---|---|---|---|---|
| struct | `AfterHook` { run: fn(&AppRequest, HttpResponse) -> HttpResponse effects clock, console, db, env, random, task } |  |  |  |
| struct | `AppConfig` { config_host: String, config_port: Int, config_http: HttpLimits, config_app: AppLimits } |  |  |  |
| enum | `AppError` { BadRequest, NotFound, Conflict, Internal } |  |  |  |
| struct | `AppLimits` { lim_query: Int, lim_json: Int, lim_shutdown: Int } |  |  |  |
| struct | `AppRequest` { app_method: String, app_path: String, app_query: List<WebParam>, app_params: List<WebParam>, app_headers: List<HttpHeader>, app_body: Bytes, app_identity: Option<AuthIdentity> } |  |  |  |
| struct | `AuthIdentity` { identity_subject: String } |  |  |  |
| enum | `AuthPolicy` { Required, Public } |  |  |  |
| struct | `AuthVerifier` { verify: fn(&AppRequest) -> Result<AuthIdentity, HttpResponse> effects clock, console, db, env, random, task } |  |  |  |
| struct | `BearerConfig` { bearer_key: Secret, bearer_audience: String } |  |  |  |
| struct | `BeforeHook` { run: fn(&AppRequest) -> Option<HttpResponse> effects clock, console, db, env, random, task } |  |  |  |
| struct | `ConfigError` { config_name: String, config_kind: String } |  |  |  |
| struct | `RouteHandler` { handle: fn(&AppRequest) -> HttpResponse effects clock, console, db, env, random, task } |  |  |  |
| struct | `Router` { router_routes: List<WebRoute>, router_before: List<BeforeHook>, router_after: List<AfterHook>, router_verifier: Option<AuthVerifier>, router_query_max: Int, router_invalid: Bool, router_mounts: List<StaticMount>, router_files: List<StaticFile>, router_wasm: Bool } |  |  |  |
| enum | `ServerError` { Config, Static, Bind } |  |  |  |
| struct | `StaticDir` { dir_url: String, dir_path: String } |  |  |  |
| struct | `StaticFile` { file_url: String, file_mime: String, file_body: Bytes } |  |  |  |
| struct | `StaticMount` { mount_prefix: String, mount_dir: String } |  |  |  |
| struct | `WebParam` { param_name: String, param_value: String } |  |  |  |
| struct | `WebRoute` { route_method: String, route_path: String, route_handler: RouteHandler, route_auth: AuthPolicy } |  |  |  |
| method | `AppConfig.app_limits(self: &AppConfig) -> AppLimits` | なし |  | 検証済みのアプリ上限を写す |
| method | `AppConfig.host(self: &AppConfig) -> String` | なし |  | 待ち受け先 IPv4 の文字列を写す |
| method | `AppConfig.http_limits(self: &AppConfig) -> HttpLimits` | なし |  | 検証済みの HTTP 上限を写す |
| method | `AppConfig.log_memory_bound(self: &AppConfig)` | console |  | 起動時に最悪の HTTP メモリ見積もりを定型の一行で出す |
| method | `AppConfig.port(self: &AppConfig) -> Int` | なし |  | 環境変数のポートは 1 から 65535、未設定は 8080 |
| method | `AppLimits.json_max_depth(self: &AppLimits) -> Int` | なし |  | 検証済みのアプリ上限を返す |
| method | `AppLimits.query_params_max(self: &AppLimits) -> Int` | なし |  | 検証済みのアプリ上限を返す |
| method | `AppLimits.shutdown_grace_ms(self: &AppLimits) -> Int` | なし |  | 検証済みのアプリ上限を返す |
| method | `AppRequest.body(self: &AppRequest) -> Bytes` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.header(self: &AppRequest, name: &String) -> Option<Bytes>` | なし |  | 前段ヘッダーも未検証の生値としてのみ返す。名前は大文字小文字無視 |
| method | `AppRequest.header_count(self: &AppRequest, name: &String) -> Int` | なし |  | ヘッダーの全出現件数を取得する（大文字小文字無視） |
| method | `AppRequest.identity(self: &AppRequest) -> Option<AuthIdentity>` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.json(self: &AppRequest) -> Result<JsonValue, HttpResponse>` | なし |  | JSONモジュールの深さ64・構文検査を適用し失敗を固定の400へ写す |
| method | `AppRequest.json_int(self: &AppRequest, name: &String) -> Result<Int, HttpResponse>` | なし |  | JSON の値を型付きで読み、欠落・型違いは400にする |
| method | `AppRequest.json_string(self: &AppRequest, name: &String) -> Result<String, HttpResponse>` | なし |  | JSON の値を型付きで読み、欠落・型違いは400にする |
| method | `AppRequest.method(self: &AppRequest) -> String` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.param(self: &AppRequest, name: &String) -> Result<String, HttpResponse>` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.param_int(self: &AppRequest, name: &String) -> Result<Int, HttpResponse>` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.path(self: &AppRequest) -> String` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.query(self: &AppRequest, name: &String) -> Result<String, HttpResponse>` | なし |  | 入力を検査して安全な結果を返す |
| method | `AppRequest.query_int(self: &AppRequest, name: &String) -> Result<Int, HttpResponse>` | なし |  | 入力を検査して安全な結果を返す |
| method | `AuthIdentity.new(subject: String) -> AuthIdentity` | なし |  | 入力を検査して安全な結果を返す |
| method | `AuthIdentity.subject(self: &AuthIdentity) -> String` | なし |  | 入力を検査して安全な結果を返す |
| method | `BearerConfig.into_verifier(self: BearerConfig) -> Result<AuthVerifier, ConfigError>` | clock |  | 待受前に時計を確認し不変設定を所有する検証クロージャを作る |
| method | `ConfigError.kind(self: &ConfigError) -> String` | なし |  | 設定値を含まない固定分類を返す |
| method | `ConfigError.name(self: &ConfigError) -> String` | なし |  | 不正な設定の変数名だけを返す |
| method | `Router.after(self: Router, hook: AfterHook) -> Router` | なし |  | 入力を検査して安全な結果を返す |
| method | `Router.before(self: Router, hook: BeforeHook) -> Router` | なし |  | 入力を検査して安全な結果を返す |
| method | `Router.dispatch(self: &Router, req: &HttpRequest) -> HttpResponse` | clock, console, db, env, random, task |  | ソケットなしで境界検査・認証・フックを適用する。内部の一覧不整合は安全な500にする |
| method | `Router.needs_auth(self: &Router) -> Bool` | なし |  | 認証が必要な経路があるか |
| method | `Router.new() -> Router` | なし |  | 認証検証器なし・問い合わせ上限100で既定拒否のルーターを作る |
| method | `Router.public_route(self: Router, method: String, path: String, handler: RouteHandler) -> Result<Router, HttpResponse>` | なし |  | 明示した公開経路だけを認証から外す |
| method | `Router.public_routes(self: &Router) -> List<String>` | なし |  | 認証を外した経路を登録順で METHOD PATH の一覧として監査可能にする |
| method | `Router.register(self: &mut Router, method: String, path: String, handler: RouteHandler, public: Bool)` | なし |  | 経路を所有したままその場で登録する。形の誤り・重なりはルーターを無効にし、serve が起動を拒否する |
| method | `Router.register_static(self: &mut Router, url_prefix: String, fs_path: String)` | なし |  | 静的配信のディレクトリを紐付ける。形の誤りはルーターを無効にし、serve が起動を拒否する |
| method | `Router.route(self: Router, method: String, path: String, handler: RouteHandler) -> Result<Router, HttpResponse>` | なし |  | 通常の経路は必ず認証必須として登録する |
| method | `Router.with_auth(self: Router, verifier: AuthVerifier) -> Router` | なし |  | 入力を検査して安全な結果を返す |
| method | `Router.with_limits(self: Router, limits: &AppLimits) -> Router` | なし |  | 入力を検査して安全な結果を返す |
| fn | `app_error_response(e: AppError) -> HttpResponse` | なし |  | ハンドラの誤りを固定文の応答へ写す（内部の詳細・秘密を返さない） |
| fn | `error_response(status: Int) -> HttpResponse` | なし |  | フレームワークのエラー本文は固定文のみ。未対応コードは安全な 500 にする |
| fn | `json_find(fields: &List<JsonField>, name: &String) -> Option<Int>` | なし |  | オブジェクトの欄の値の位置を名前で引く（重複は解釈の段階で拒否済み） |
| fn | `json_input(req: &AppRequest, limit: Int) -> Result<JsonValue, HttpResponse>` | なし |  | 型付きの要求の JSON を読む。GET は req クエリ、それ以外は本文。上限超過 413・構文と深さ 400 |
| fn | `json_int_ok(value: Int) -> Bool` | なし |  | JSON の Int は絶対値が 2^53-1 以下（ADR 0041 決定 5） |
| fn | `json_int_text(value: Int) -> Option<Bytes>` | なし |  | Int を JSON の数にする。範囲外は None |
| fn | `json_output(body: Bytes) -> HttpResponse` | なし |  | 型付きの 200 応答。JSON・nosniff・no-store を必ず付ける |
| fn | `json_quote(text: &String) -> Bytes` | なし |  | 文字列を JSON の文字列リテラルにする（引用符・逆斜線・制御文字を退避する） |
| fn | `load_bearer_config() -> Result<BearerConfig, ConfigError>` | env |  | 起動時に鍵と audience を一回読み不正値を固定分類で拒否する |
| fn | `load_config() -> Result<AppConfig, ConfigError>` | env |  | 環境変数を読み、無制限値を含む不正な設定を起動前に拒否する |
| fn | `load_static(router: Router) -> Result<Router, ServerError>` | fs |  | 紐付けたディレクトリの通常のファイルを読み込む（起動時に 1 度）。上限超過・読めない・重複は起動を拒否する |
| fn | `serve(router: Router, port: Int) -> Result<Unit, ServerError>` | clock, console, env, fs, net.server, task.spawn, task.suspend |  | ルーターを検証して待ち受ける。形の誤り・設定・認証鍵・静的配信の失敗は、待ち受ける前に起動を拒否する（fail-closed） |
| fn | `unit()` | なし |  | Unit の値（組の空の形を書けないので、生成した復号が使う） |
| fn | `validate<T>(value: Option<T>) -> Result<T, HttpResponse>` | なし |  | 篩型 T.check の Option を固定の 400 応答へ写す |
| fn | `verify_bearer(key: &Secret, audience: &String, token: &Bytes, now: Int) -> Result<AuthIdentity, String>` | なし |  | 受信トークンを署名検証後に解釈し主体だけを返す |
