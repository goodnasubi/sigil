// host から線形メモリへ所有値を作る間の割り当てを記録する。
// 変換途中の値は型付きの破棄に渡せないため、まだ Wasm に渡していないブロックを一つずつ返す。
class WasmBoundaryExhausted extends Error {}

function wasmBoundaryStop(func) {
  return { kind: "ResourceExhausted", func, line: null, during: null };
}

function wasmBoundaryAlloc(free) {
  const blocks = [];
  return {
    alloc(f, size) {
      // JS のサイズが Wasm の i32 引数で折り返さないようにする。
      if (size > 0xffffffff) throw new WasmBoundaryExhausted();
      const ptr = f(size);
      if (ptr === 0) throw new WasmBoundaryExhausted();
      blocks.push(ptr);
      return ptr;
    },
    transfer() {
      blocks.length = 0;
    },
    release() {
      while (blocks.length > 0) free(blocks.pop());
    },
  };
}
