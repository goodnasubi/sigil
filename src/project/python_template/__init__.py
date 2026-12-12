"""Sigil の Python 束縛（`sigil build --python` の生成物。直接編集しない）。

CPython 3.13 以上の標準ライブラリだけを使う。ネイティブのコードは子プロセスだけが読み込む。
"""

import hashlib
import os
import select
import struct
import subprocess
import sys
import threading
import time

__all__ = ["Session", "SigilAbortError", "SigilLimitError"]

_SPEC = bytes.fromhex("@@SPEC_HEX@@")
_DIGEST = hashlib.sha256(_SPEC).digest()
_VERSION = 1
# (名前, 引数の個数, 応答の上限バイト数)
_ENTRIES = (@@ENTRIES@@)
_MAX_LIMIT = max(limit for _, _, limit in _ENTRIES)
_WORKER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_worker.py")
_DEFAULT_DEADLINE = 30.0

_OP_START = 1
_OP_CALL = 2
_OP_END = 5
_TAG_INT = 1
_FAIL_LIMIT = 5
_FAIL_ABORT = 6
_I64_MIN = -(1 << 63)
_I64_MAX = (1 << 63) - 1


class SigilLimitError(Exception):
    """確認できた資源上限・期限・応答容量の超過。"""


class SigilAbortError(Exception):
    """異常停止・子の消失・通信異常。セッションは失効する。"""


class _Deadline(Exception):
    pass


class _Broken(Exception):
    pass


class Session:
    """子プロセスを一つ持つセッション。同時に一要求だけを扱う（複数スレッドからの呼び出しは直列化する）。"""

    def __init__(self, *, deadline=_DEFAULT_DEADLINE):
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
        self._spawn()
        try:
            self._request(_OP_START, b"")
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

    # -- 子プロセス ---------------------------------------------------------

    def _spawn(self):
        req_r, req_w = os.pipe()
        resp_r, resp_w = os.pipe()
        try:
            self._proc = subprocess.Popen(
                [sys.executable, "-I", _WORKER, str(req_r), str(resp_w)],
                stdin=subprocess.DEVNULL,
                pass_fds=(req_r, resp_w),
            )
        except BaseException:
            os.close(req_w)
            os.close(resp_r)
            raise
        finally:
            os.close(req_r)
            os.close(resp_w)
        os.set_blocking(req_w, False)
        self._to_child = req_w
        self._from_child = resp_r
        self._state = "open"

    def _release(self, kill):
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
        return proc

    def _invalidate(self):
        self._state = "invalid"
        self._release(kill=True)

    def close(self):
        with self._lock:
            if self._state == "open":
                try:
                    self._request(_OP_END, b"", deadline=2.0)
                except Exception:
                    pass
            if self._state in ("open", "invalid"):
                self._release(kill=False)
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
            raise SigilLimitError(f"期限（{deadline} 秒）内に応答がなかった") from None
        except (EOFError, OSError, _Broken) as error:
            proc = self._proc
            self._invalidate()
            status = "" if proc is None or proc.returncode is None else f"。子の終了状態 {proc.returncode}"
            raise SigilAbortError(f"子との通信が壊れた（{error!r}）{status}") from None
        return struct.unpack("<I", body[:4])[0], body[4:]

    def _request(self, op, data, deadline=None):
        with self._lock:
            return self._request_locked(op, data, deadline)

    def _request_locked(self, op, data, deadline):
        if self._state == "invalid":
            raise SigilAbortError("セッションは失効している")
        if self._state != "open":
            raise ValueError("セッションは閉じている")
        header = struct.pack("<I", _VERSION) + _DIGEST + struct.pack("<I", op)
        rc, body = self._exchange(header + data, self._deadline if deadline is None else deadline)
        if rc == 2:
            raise SigilLimitError("応答の容量が上限を超える")
        if rc != 0:
            self._invalidate()
            raise SigilAbortError(f"ライブラリが要求を拒否した（戻り値 {rc}。版・仕様の不一致か不正な要求）")
        return self._decode(body)

    def _decode(self, body):
        if len(body) < 4:
            self._invalidate()
            raise SigilAbortError("応答が壊れている")
        (tag,) = struct.unpack("<I", body[:4])
        rest = body[4:]
        if tag == 0:
            return rest
        if tag == 1 and len(rest) >= 12:
            kind, size = struct.unpack("<IQ", rest[:12])
            detail = rest[12:]
            if len(detail) == size:
                text = detail.decode("utf-8", "replace")
                if kind == _FAIL_LIMIT:
                    raise SigilLimitError(text or "資源上限を超えた")
                if kind == _FAIL_ABORT:
                    self._invalidate()
                    raise SigilAbortError(text or "異常停止")
        self._invalidate()
        raise SigilAbortError("応答が壊れている")

    def _call(self, index, args):
        name, arity, _ = _ENTRIES[index]
        if len(args) != arity:
            raise TypeError(f"{name}() は引数を {arity} 個取る（{len(args)} 個渡された）")
        data = struct.pack("<IQ", index, arity)
        for value in args:
            if type(value) is not int:
                raise TypeError(f"{name}() の引数は int（{type(value).__name__} は不可）")
            if not _I64_MIN <= value <= _I64_MAX:
                raise TypeError(f"{name}() の引数が符号付き 64 ビットの範囲外")
            data += struct.pack("<Iq", _TAG_INT, value)
        body = self._request(_OP_CALL, data)
        if len(body) != 8:
            self._invalidate()
            raise SigilAbortError("応答が壊れている")
        return struct.unpack("<q", body)[0]

@@METHODS@@
