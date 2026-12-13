#!/usr/bin/env python3
"""Cargo.lock から CycloneDX 1.5 の部品表（JSON）を標準出力へ書く。

- 入力は Cargo.lock だけ（ネットワーク・外部ツール不要、Python 3.11 以上の標準ライブラリのみ）。
- 出力は決定的（時刻・乱数を含まない）。同じ Cargo.lock なら同じ出力になる。
- ライセンスは Cargo.lock に無いので書かない（NOASSERTION 相当は省く）。
- 開発・試験だけに使う依存も含む（Cargo.lock の全件）。実行時の依存だけを切り出してはいない。
使い方: python3 scripts/gen-sbom.py [Cargo.lock] > sbom.cdx.json
"""
import json
import sys
import tomllib


def component(pkg: dict) -> dict:
    name, version = pkg["name"], pkg["version"]
    source = pkg.get("source", "")
    purl = f"pkg:cargo/{name}@{version}"
    c = {"type": "library", "bom-ref": purl, "name": name, "version": version, "purl": purl}
    if source.startswith("registry+"):
        c["externalReferences"] = [{"type": "distribution", "url": f"https://crates.io/crates/{name}/{version}"}]
    if "checksum" in pkg:
        c["hashes"] = [{"alg": "SHA-256", "content": pkg["checksum"]}]
    if source and not source.startswith("registry+"):
        c["properties"] = [{"name": "cargo:source", "value": source}]
    return c


def main() -> int:
    path = sys.argv[1] if len(sys.argv) > 1 else "Cargo.lock"
    with open(path, "rb") as f:
        lock = tomllib.load(f)
    pkgs = sorted(lock.get("package", []), key=lambda p: (p["name"], p["version"]))
    root = [p for p in pkgs if "source" not in p]
    deps = [p for p in pkgs if "source" in p]
    bom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "component": {"type": "application", "name": "sigil", "bom-ref": "sigil"} if root else None,
            "properties": [{"name": "sigil:scope", "value": "Cargo.lock の全件（開発・試験用を含む）"}],
        },
        "components": [component(p) for p in deps],
    }
    if not root:
        del bom["metadata"]["component"]
    json.dump(bom, sys.stdout, ensure_ascii=False, indent=2, sort_keys=True)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
