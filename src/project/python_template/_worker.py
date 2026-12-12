"""Sigil の Python 束縛の子プロセス（生成物。直接編集しない）。

引数は要求用・応答用のパイプの fd。親は長さ付き（u64 リトルエンディアン）で要求を送り、応答を受ける。
"""

import ctypes
import hashlib
import mmap
import os
import struct
import sys

_SPEC = bytes.fromhex("@@SPEC_HEX@@")
_DIGEST = hashlib.sha256(_SPEC).digest()
# (名前, 引数の個数, 応答の上限バイト数)
_LIMITS = (@@LIMITS@@)
_MAX_LIMIT = max(_LIMITS)
_MAX_REQUEST = 64 + 16 * @@MAX_ARITY@@
_OP_CALL = 2


def _read_exact(fd, size):
    chunks = []
    while size:
        chunk = os.read(fd, size)
        if not chunk:
            return None
        chunks.append(chunk)
        size -= len(chunk)
    return b"".join(chunks)


def _write_all(fd, data):
    view = memoryview(data)
    while view:
        view = view[os.write(fd, view) :]


def main():
    request_fd, response_fd = int(sys.argv[1]), int(sys.argv[2])
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "libsigil.so")
    library = ctypes.CDLL(path)
    entry = library.sigil_py_v1
    entry.argtypes = [
        ctypes.c_void_p,
        ctypes.c_uint64,
        ctypes.c_void_p,
        ctypes.c_uint64,
        ctypes.POINTER(ctypes.c_uint64),
    ]
    entry.restype = ctypes.c_int32
    area = mmap.mmap(-1, _MAX_LIMIT)
    out = ctypes.addressof(ctypes.c_char.from_buffer(area))
    written = ctypes.c_uint64(0)
    while True:
        head = _read_exact(request_fd, 8)
        if head is None:
            return 0
        (size,) = struct.unpack("<Q", head)
        if size > _MAX_REQUEST:
            return 3
        request = _read_exact(request_fd, size)
        if request is None:
            return 3
        cap = _MAX_LIMIT
        if len(request) >= 44 and struct.unpack("<I", request[36:40])[0] == _OP_CALL:
            (index,) = struct.unpack("<I", request[40:44])
            if index < len(_LIMITS):
                cap = _LIMITS[index]
        buffer = ctypes.create_string_buffer(bytes(request), len(request)) if request else None
        written.value = 0
        rc = entry(ctypes.addressof(buffer) if buffer else None, len(request), out, cap, ctypes.byref(written))
        reply = area[: written.value] if rc == 0 else b""
        _write_all(response_fd, struct.pack("<QI", 4 + len(reply), rc & 0xFFFFFFFF) + reply)


if __name__ == "__main__":
    sys.exit(main())
