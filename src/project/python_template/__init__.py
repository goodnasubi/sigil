"""Sigil の Python 束縛（`sigil build --python` の生成物。直接編集しない）。

CPython 3.13 以上の標準ライブラリだけを使う。ネイティブのコードは子プロセスだけが読み込む。
"""

import dataclasses
import hashlib
import math
import os
import select
import struct
import subprocess
import sys
import threading
import time

__all__ = [@@ALL@@]

_SPEC = bytes.fromhex("@@SPEC_HEX@@")
_DIGEST = hashlib.sha256(_SPEC).digest()
_VERSION = 1
# (名前, 引数の型の番号, 戻り値（Result なら Ok 側）の型の番号, Err の型の番号（なければ -1）, 応答の上限バイト数)
_ENTRIES = (@@ENTRIES@@)
_MAX_LIMIT = max(entry[4] for entry in _ENTRIES)
_WORKER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_worker.py")
_DEFAULT_DEADLINE = 30.0

_OP_START = 1
_OP_CALL = 2
_OP_COPY = 3
_OP_RELEASE = 4
_OP_END = 5
_ARG_VALUE = 1
_ARG_HANDLE = 2
_FAIL_TYPE = 1
_FAIL_CONTRACT = 2
_FAIL_RESULT = 3
_FAIL_PERMISSION = 4
_FAIL_LIMIT = 5
_FAIL_ABORT = 6
_FAIL_REFERENCE = 7
# 許可（決定 5）。初版は console だけ。
_PERMISSIONS = {"console": 1}
# 呼び出しの終わりに子が標準出力・標準エラーへ書く区切りの印（NUL, 名前, NUL, 呼び出し番号）。
_MARK = b"\x00SIGIL-CALL-END\x00"
_MARK_LEN = len(_MARK) + 16  # 印 + セッション番号 u64 + 呼び出し番号 u64
# 1 回の呼び出しで残す出力の上限。超えた分は読み捨てる（子を止めないため）。
_CAPTURE_MAX = 1 << 26
_I64_MIN = -(1 << 63)
_I64_MAX = (1 << 63) - 1


class SigilContractError(Exception):
    """篩型・事前条件・事後条件の違反。`kind` は precondition・postcondition・refinement。"""

    def __init__(self, message, function="", kind="", type_name=""):
        super().__init__(message)
        self.function = function
        self.kind = kind
        self.type_name = type_name


class SigilResultError(Exception):
    """最上位の Result が Err だった。`value` は Err の内容の複製。"""

    def __init__(self, message, function="", value=None):
        super().__init__(message)
        self.function = function
        self.value = value


class SigilLimitError(Exception):
    """確認できた資源上限・期限・応答容量の超過。"""

    def __init__(self, message, function="", kind=""):
        super().__init__(message)
        self.function = function
        self.kind = kind


class SigilAbortError(Exception):
    """異常停止・子の消失・通信異常。セッションは失効する。"""

    def __init__(self, message, function="", kind=""):
        super().__init__(message)
        self.function = function
        self.kind = kind


# -- 型の表 ------------------------------------------------------------------
@@CLASSES@@

# 種類ごとの表。("int",)・("list", 要素)・("tuple", (要素, ...))・("refined", 基底)・
# ("struct", クラス, (フィールド名, ...), (型, ...))・("enum", 基底クラス, (変種のクラス, ...), ((型, ...), ...))
_TYPES = (@@TYPES@@)
_TYPE_NAMES = (@@TYPE_NAMES@@)


class _Deadline(Exception):
    pass


class _Broken(Exception):
    pass


def _bad(path, expected, value):
    return TypeError(f"{path}: {expected} が要る（{type(value).__name__} は不可）")


def _enc(tid, value, out, path, active):
    kind = _TYPES[tid]
    tag = kind[0]
    if tag == "int":
        if type(value) is not int:
            raise _bad(path, "int", value)
        if not _I64_MIN <= value <= _I64_MAX:
            raise TypeError(f"{path}: 符号付き 64 ビットの範囲外")
        out += struct.pack("<q", value)
    elif tag == "bool":
        if type(value) is not bool:
            raise _bad(path, "bool", value)
        out.append(1 if value else 0)
    elif tag == "unit":
        if value is not None:
            raise _bad(path, "None", value)
    elif tag == "float":
        if type(value) is not float:
            raise _bad(path, "float", value)
        if not math.isfinite(value):
            raise TypeError(f"{path}: NaN と ±inf は渡せない")
        out += struct.pack("<d", value)
    elif tag == "str":
        if type(value) is not str:
            raise _bad(path, "str", value)
        try:
            raw = value.encode("utf-8")
        except UnicodeEncodeError:
            raise TypeError(f"{path}: 厳密な UTF-8 にできない文字列") from None
        out += struct.pack("<Q", len(raw)) + raw
    elif tag == "bytes":
        if type(value) is not bytes:
            raise _bad(path, "bytes", value)
        out += struct.pack("<Q", len(value)) + value
    elif tag == "list":
        if type(value) is not list:
            raise _bad(path, "list", value)
        _enter(value, path, active)
        out += struct.pack("<Q", len(value))
        for i, item in enumerate(value):
            _enc(kind[1], item, out, f"{path}[{i}]", active)
        active.discard(id(value))
    elif tag == "tuple":
        if type(value) is not tuple or len(value) != len(kind[1]):
            raise TypeError(f"{path}: 長さ {len(kind[1])} の tuple が要る")
        for i, (child, item) in enumerate(zip(kind[1], value)):
            _enc(child, item, out, f"{path}[{i}]", active)
    elif tag == "refined":
        _enc(kind[1], value, out, path, active)
    elif tag == "struct":
        if type(value) is not kind[1]:
            raise _bad(path, kind[1].__name__, value)
        _enter(value, path, active)
        for name, child in zip(kind[2], kind[3]):
            _enc(child, getattr(value, name), out, f"{path}.{name}", active)
        active.discard(id(value))
    elif tag == "enum":
        try:
            index = kind[2].index(type(value))
        except ValueError:
            raise _bad(path, kind[1].__name__, value) from None
        _enter(value, path, active)
        out += struct.pack("<I", index)
        for i, child in enumerate(kind[3][index]):
            _enc(child, getattr(value, f"_{i}"), out, f"{path}._{i}", active)
        active.discard(id(value))
    else:
        raise AssertionError(tag)


def _enter(value, path, active):
    if id(value) in active:
        raise TypeError(f"{path}: 循環する値は渡せない")
    active.add(id(value))


class _Reader:
    __slots__ = ("buf", "pos")

    def __init__(self, buf, pos=0):
        self.buf = buf
        self.pos = pos

    def take(self, n):
        end = self.pos + n
        if n < 0 or end > len(self.buf):
            raise _Broken("応答の値が足りない")
        chunk = self.buf[self.pos : end]
        self.pos = end
        return chunk

    def unpack(self, fmt):
        return struct.unpack(fmt, self.take(struct.calcsize(fmt)))[0]


_ZERO_WIDTH_MAX = 1 << 22


def _min_size(tid):
    """型 tid の符号化の最小バイト数（個数の検査に使う。Unit だけの型は 0）。"""
    kind = _TYPES[tid]
    tag = kind[0]
    if tag in ("int", "float", "str", "bytes", "list"):
        return 8
    if tag == "bool":
        return 1
    if tag == "unit":
        return 0
    if tag == "tuple":
        return sum(_min_size(child) for child in kind[1])
    if tag == "refined":
        return _min_size(kind[1])
    if tag == "struct":
        return sum(_min_size(child) for child in kind[3])
    return 4  # enum: 変種の番号


def _dec(tid, r):
    kind = _TYPES[tid]
    tag = kind[0]
    if tag == "int":
        return r.unpack("<q")
    if tag == "bool":
        v = r.unpack("<B")
        if v > 1:
            raise _Broken("不正な Bool")
        return v == 1
    if tag == "unit":
        return None
    if tag == "float":
        return r.unpack("<d")
    if tag == "str":
        try:
            return r.take(r.unpack("<Q")).decode("utf-8")
        except UnicodeDecodeError:
            raise _Broken("不正な UTF-8") from None
    if tag == "bytes":
        return bytes(r.take(r.unpack("<Q")))
    if tag == "list":
        n = r.unpack("<Q")
        width = _min_size(kind[1])
        if width == 0:
            if n > _ZERO_WIDTH_MAX:
                raise _Broken("個数が不正")
        elif n > (len(r.buf) - r.pos) // width:
            raise _Broken("個数が不正")
        return [_dec(kind[1], r) for _ in range(n)]
    if tag == "tuple":
        return tuple(_dec(child, r) for child in kind[1])
    if tag == "refined":
        return _dec(kind[1], r)
    if tag == "struct":
        return kind[1](*[_dec(child, r) for child in kind[3]])
    if tag == "enum":
        index = r.unpack("<I")
        if index >= len(kind[2]):
            raise _Broken("不正な変種")
        return kind[2][index](*[_dec(child, r) for child in kind[3][index]])
    raise AssertionError(tag)


def _decode_whole(tid, body):
    r = _Reader(body)
    value = _dec(tid, r)
    if r.pos != len(body):
        raise _Broken("応答に余りがある")
    return value


def _permission_mask(allow, what):
    """許可の指定（名前の集合）をビット列にする。未知の名前・文字列そのものは拒否する。"""
    if isinstance(allow, (str, bytes)) or not hasattr(allow, "__iter__"):
        raise TypeError(f"{what} は許可の名前の集合（例: {{\"console\"}}）")
    mask = 0
    for name in allow:
        bit = _PERMISSIONS.get(name) if isinstance(name, str) else None
        if bit is None:
            raise TypeError(f"{what}: 未知の許可 {name!r}（使えるのは {sorted(_PERMISSIONS)}）")
        mask |= bit
    return mask


class _Capture:
    """子の標準出力または標準エラーを、別スレッドで読み続けて呼び出しごとに切り分ける。"""

    def __init__(self, fd, session):
        self._fd = fd
        # セッション番号は親が乱数で決め、子の中の利用者プログラムからは読めない。
        # 出力が同じ印の並びを書いても、これと一致しなければ通常の出力として残す。
        self._tag = _MARK + struct.pack("<Q", session)
        self._cond = threading.Condition()
        self._pending = bytearray()
        self._carry = b""
        self._done = {}
        self._eof = False
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()

    def _keep(self, data):
        """今回の呼び出しの出力として先頭から上限までを保存し、それを超えた分は読み捨てる。"""
        room = _CAPTURE_MAX - len(self._pending)
        if room > 0:
            self._pending += data[:room]

    def _run(self):
        carry = b""  # 印の途中かもしれない末尾（まだ保存しない）
        while True:
            try:
                chunk = os.read(self._fd, 65536)
            except OSError:
                chunk = b""
            with self._cond:
                if not chunk:
                    self._carry = carry
                    self._eof = True
                    self._cond.notify_all()
                    return
                data = carry + chunk
                while True:
                    at = data.find(self._tag)
                    if at < 0 or at + _MARK_LEN > len(data):
                        break
                    (seq,) = struct.unpack("<Q", data[at + len(self._tag) : at + _MARK_LEN])
                    self._keep(data[:at])
                    self._done[seq] = bytes(self._pending)
                    self._pending.clear()
                    data = data[at + _MARK_LEN :]
                    self._cond.notify_all()
                keep = max(0, len(data) - (_MARK_LEN - 1))
                self._keep(data[:keep])
                carry = data[keep:]
                self._carry = carry

    def take(self, seq, timeout):
        """呼び出し番号 seq の出力を取り出す。印が来なければ（子が消えたなど）届いている分を返す。"""
        end = time.monotonic() + timeout
        with self._cond:
            while seq not in self._done and not self._eof:
                left = end - time.monotonic()
                if left <= 0:
                    break
                self._cond.wait(left)
            if seq in self._done:
                return self._done.pop(seq)
            data = bytes((self._pending + self._carry)[:_CAPTURE_MAX])
            self._pending.clear()
            return data

    def join(self):
        self._thread.join(timeout=2.0)


class Handle:
    """子の台帳にある値への取っ手。`to_python()` で全体を複製し、`close()` で解放する。"""

    __slots__ = ("_session", "_type", "_slot", "_gen", "_open")

    def __init__(self, session, type_id, slot, gen):
        self._session = session
        self._type = type_id
        self._slot = slot
        self._gen = gen
        self._open = True

    def __repr__(self):
        state = "open" if self._open else "closed"
        return f"<Handle {_TYPE_NAMES[self._type]} {state}>"

    def to_python(self):
        """値全体を Python の値に複製する。"""
        return self._session._copy(self)

    def close(self):
        """解放する。二度目は何もしない。"""
        self._session._release(self)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False


class Session:
    """子プロセスを一つ持つセッション。同時に一要求だけを扱う（複数スレッドからの呼び出しは直列化する）。"""

    def __init__(self, *, deadline=_DEFAULT_DEADLINE, allow=()):
        self._ceiling = _permission_mask(allow, "Session(allow=...)")
        if isinstance(deadline, bool) or not isinstance(deadline, (int, float)):
            raise TypeError("deadline は秒数（数値）")
        if not 0 < deadline < float("inf"):
            raise ValueError("deadline は正の有限な秒数")
        self._deadline = float(deadline)
        self._lock = threading.RLock()
        self._proc = None
        self._to_child = -1
        self._from_child = -1
        self._state = "new"
        self._id = int.from_bytes(os.urandom(8), "little") or 1
        self._handles = {}
        self._end_live = None
        self._calls = 0
        self._stdout = b""
        self._stderr = b""
        self._captures = ()
        self._spawn()
        try:
            self._request(_OP_START, struct.pack("<QQ", self._id, self._ceiling))
        except BaseException:
            self.close()
            raise

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False

    def __del__(self):
        try:
            self.close()
        except Exception:
            pass

    @property
    def stdout(self):
        """直近の呼び出しが標準出力へ書いた bytes（失敗した呼び出しの分も含む）。"""
        return self._stdout

    @property
    def stderr(self):
        """直近の呼び出しが標準エラーへ書いた bytes（失敗した呼び出しの分も含む）。"""
        return self._stderr

    @property
    def live_handles(self):
        """この親が持つ、まだ解放していない取っ手の個数。"""
        return len(self._handles)

    # -- 子プロセス ---------------------------------------------------------

    def _spawn(self):
        req_r, req_w = os.pipe()
        resp_r, resp_w = os.pipe()
        try:
            self._proc = subprocess.Popen(
                [sys.executable, "-I", _WORKER, str(req_r), str(resp_w)],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                pass_fds=(req_r, resp_w),
            )
        except BaseException:
            os.close(req_w)
            os.close(resp_r)
            raise
        finally:
            os.close(req_r)
            os.close(resp_w)
        self._captures = (_Capture(self._proc.stdout.fileno(), self._id), _Capture(self._proc.stderr.fileno(), self._id))
        os.set_blocking(req_w, False)
        self._to_child = req_w
        self._from_child = resp_r
        self._state = "open"

    def _release_process(self, kill):
        proc, self._proc = self._proc, None
        for name in ("_to_child", "_from_child"):
            fd = getattr(self, name)
            setattr(self, name, -1)
            if fd >= 0:
                try:
                    os.close(fd)
                except OSError:
                    pass
        if proc is not None:
            if kill and proc.poll() is None:
                proc.kill()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            for capture in self._captures:
                capture.join()
            for stream in (proc.stdout, proc.stderr):
                try:
                    stream.close()
                except OSError:
                    pass
        return proc

    def _invalidate(self):
        """子を失った（または信用できない）。親の全取っ手を失効させ、死んだ子には何も送らない。"""
        self._state = "invalid"
        for handle in reversed(list(self._handles.values())):
            handle._open = False
        self._handles.clear()
        self._release_process(kill=True)

    def close(self):
        with self._lock:
            if self._state == "open":
                self._state = "closing"
                try:
                    for handle in reversed(list(self._handles.values())):
                        self._release_locked(handle)
                    body = self._request_locked(_OP_END, b"", 2.0, closing=True)
                    self._end_live = struct.unpack("<Q", body[:8])[0] if len(body) == 8 else None
                except Exception:
                    self._invalidate()
            if self._state in ("closing", "invalid"):
                self._release_process(kill=False)
            self._state = "closed"

    # -- 通信 --------------------------------------------------------------

    def _send(self, data, limit):
        view = memoryview(data)
        while view:
            left = limit - time.monotonic()
            if left <= 0:
                raise _Deadline
            _, writable, _ = select.select([], [self._to_child], [], left)
            if not writable:
                raise _Deadline
            try:
                n = os.write(self._to_child, view[:4096])
            except BlockingIOError:
                continue
            view = view[n:]

    def _recv(self, size, limit):
        chunks = []
        while size:
            left = limit - time.monotonic()
            if left <= 0:
                raise _Deadline
            readable, _, _ = select.select([self._from_child], [], [], left)
            if not readable:
                raise _Deadline
            chunk = os.read(self._from_child, size)
            if not chunk:
                raise EOFError
            chunks.append(chunk)
            size -= len(chunk)
        return b"".join(chunks)

    def _exchange(self, payload, deadline):
        limit = time.monotonic() + deadline
        try:
            self._send(struct.pack("<Q", len(payload)) + payload, limit)
            (size,) = struct.unpack("<Q", self._recv(8, limit))
            if not 4 <= size <= _MAX_LIMIT + 4:
                raise _Broken(f"応答の長さが不正: {size}")
            body = self._recv(size, limit)
        except _Deadline:
            self._invalidate()
            raise SigilLimitError(f"期限（{deadline} 秒）内に応答がなかった", kind="deadline") from None
        except (EOFError, OSError, _Broken) as error:
            proc = self._proc
            self._invalidate()
            status = "" if proc is None or proc.returncode is None else f"。子の終了状態 {proc.returncode}"
            raise SigilAbortError(f"子との通信が壊れた（{error!r}）{status}", kind="channel") from None
        return struct.unpack("<I", body[:4])[0], body[4:]

    def _request(self, op, data, deadline=None):
        with self._lock:
            return self._request_locked(op, data, deadline)

    def _request_locked(self, op, data, deadline, closing=False):
        if self._state == "invalid":
            raise SigilAbortError("セッションは失効している", kind="invalid")
        if self._state == "closing" and not closing:
            raise ValueError("セッションは終了処理中")
        if self._state not in ("open", "closing"):
            raise ValueError("セッションは閉じている")
        header = struct.pack("<I", _VERSION) + _DIGEST + struct.pack("<I", op)
        rc, body = self._exchange(header + data, self._deadline if deadline is None else deadline)
        if rc == 2:
            raise SigilLimitError("応答の容量が上限を超える", kind="capacity")
        if rc != 0:
            self._invalidate()
            raise SigilAbortError(
                f"ライブラリが要求を拒否した（戻り値 {rc}。版・仕様の不一致か不正な要求）", kind="protocol"
            )
        return self._decode(body)

    def _decode(self, body):
        """応答の本体を返す。値なら `bytes`、取っ手なら `(型, スロット, 世代)`。失敗は例外にする。"""
        if len(body) < 4:
            self._invalidate()
            raise SigilAbortError("応答が壊れている", kind="response")
        (tag,) = struct.unpack("<I", body[:4])
        rest = body[4:]
        if tag == 0:
            return rest
        if tag == 3 and len(rest) == 20:
            return struct.unpack("<IQQ", rest)
        if tag == 1 and len(rest) >= 12:
            kind, size = struct.unpack("<IQ", rest[:12])
            detail = rest[12:]
            if len(detail) == size:
                self._raise(kind, detail)
        self._invalidate()
        raise SigilAbortError("応答が壊れている", kind="response")

    def _raise(self, kind, detail):
        parts = detail.split(b"\n", 2) if detail else [b"", b"", b""]
        while len(parts) < 3:
            parts.append(b"")
        function = parts[0].decode("utf-8", "replace")
        reason = parts[1].decode("utf-8", "replace")
        extra = parts[2]
        label = f"{function}: {reason}" if function else reason
        if kind == _FAIL_TYPE:
            raise TypeError(f"{label}（ネイティブ側の再検査で拒否）")
        if kind == _FAIL_CONTRACT:
            type_name = ""
            if reason == "refinement" and len(extra) == 8:
                (tid,) = struct.unpack("<q", extra)
                type_name = _TYPE_NAMES[tid] if 0 <= tid < len(_TYPE_NAMES) else ""
                label = f"{function}: 篩型 {type_name} の条件を満たさない"
            elif extra:
                label = f"{label}: {extra.decode('utf-8', 'replace')}"
            raise SigilContractError(label, function, reason, type_name)
        if kind == _FAIL_RESULT:
            index = next((i for i, e in enumerate(_ENTRIES) if e[0] == function), -1)
            value = None
            if index >= 0 and _ENTRIES[index][3] >= 0:
                try:
                    value = _decode_whole(_ENTRIES[index][3], extra)
                except _Broken:
                    self._invalidate()
                    raise SigilAbortError("Err の内容が壊れている", function, "response") from None
            raise SigilResultError(f"{function} が Err を返した: {value!r}", function, value)
        if kind == _FAIL_PERMISSION:
            raise PermissionError(label)
        if kind == _FAIL_LIMIT:
            raise SigilLimitError(label, function, reason)
        if kind == _FAIL_REFERENCE:
            raise ReferenceError(label)
        self._invalidate()
        raise SigilAbortError(label, function, reason)

    # -- 呼び出し -----------------------------------------------------------

    def _call(self, index, args, allow=(), stdin=b""):
        name, params, ok_type, _, _ = _ENTRIES[index]
        if len(args) != len(params):
            raise TypeError(f"{name}() は引数を {len(params)} 個取る（{len(args)} 個渡された）")
        mask = _permission_mask(allow, f"{name}(allow=...)")
        if isinstance(stdin, (bytes, bytearray, memoryview)):
            stdin = bytes(stdin)
        else:
            raise TypeError(f"{name}(stdin=...) は bytes")
        with self._lock:
            self._stdout = self._stderr = b""
            self._calls += 1
            seq = self._calls
            data = bytearray(struct.pack("<IQQQQ", index, len(params), mask, seq, len(stdin)))
            data += stdin
            try:
                for i, (tid, value) in enumerate(zip(params, args)):
                    if isinstance(value, Handle):
                        self._check_handle(value, tid, f"{name}() の引数 {i}")
                        data += struct.pack("<IQQQQ", _ARG_HANDLE, 24, self._id, value._slot, value._gen)
                        continue
                    payload = bytearray()
                    _enc(tid, value, payload, f"{name}() の引数 {i}", set())
                    data += struct.pack("<IQ", _ARG_VALUE, len(payload)) + payload
            except RecursionError:
                raise TypeError(f"{name}(): 値の入れ子が深すぎる") from None
            try:
                body = self._request_locked(_OP_CALL, bytes(data), None)
            except SigilLimitError as error:
                if error.kind != "capacity":  # 容量不足は実行前に拒否されるので、出力も印もない
                    self._collect(seq)
                raise
            except BaseException:
                self._collect(seq)
                raise
            self._collect(seq)
            return self._result(name, ok_type, body)

    def _collect(self, seq):
        """今回の呼び出しの標準出力・標準エラーを取り込む（実行まで進まなかった呼び出しは空）。"""
        if not self._captures:
            return
        out, err = self._captures
        self._stdout = out.take(seq, 1.0)
        self._stderr = err.take(seq, 1.0)

    def _result(self, name, ok_type, body):
        try:
            if isinstance(body, tuple):
                type_id, slot, gen = body
                if type_id != ok_type:
                    raise _Broken("取っ手の型が合わない")
                handle = Handle(self, type_id, slot, gen)
                self._handles[(slot, gen)] = handle
                return handle
            return _decode_whole(ok_type, body)
        except (_Broken, struct.error, RecursionError):
            self._invalidate()
            raise SigilAbortError(f"{name}: 応答が壊れている", name, "response") from None

    def _check_handle(self, handle, tid, where):
        if handle._session is not self:
            raise ReferenceError(f"{where}: 別のセッションの取っ手")
        if not handle._open:
            raise ReferenceError(f"{where}: 解放済みの取っ手")
        if handle._type != tid:
            raise TypeError(f"{where}: 取っ手の型 {_TYPE_NAMES[handle._type]} は {_TYPE_NAMES[tid]} ではない")

    def _copy(self, handle):
        with self._lock:
            if handle._session is not self:
                raise ReferenceError("別のセッションの取っ手")
            if not handle._open:
                raise ReferenceError("解放済みの取っ手")
            body = self._request_locked(_OP_COPY, struct.pack("<QQQ", self._id, handle._slot, handle._gen), None)
            if isinstance(body, tuple):
                self._invalidate()
                raise SigilAbortError("応答が壊れている", kind="response")
            try:
                return _decode_whole(handle._type, body)
            except (_Broken, struct.error, RecursionError):
                self._invalidate()
                raise SigilAbortError("応答が壊れている", kind="response") from None

    def _release(self, handle):
        with self._lock:
            self._release_locked(handle)

    def _release_locked(self, handle):
        if not handle._open:
            return
        if handle._session is not self or self._state not in ("open", "closing"):
            handle._open = False
            return
        handle._open = False
        self._handles.pop((handle._slot, handle._gen), None)
        self._request_locked(_OP_RELEASE, struct.pack("<QQQ", self._id, handle._slot, handle._gen), None, closing=True)

@@METHODS@@
