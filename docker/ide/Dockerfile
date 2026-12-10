# IDE 用の OCI イメージ（ADR 0093 決定 4。Issue #1024）。単一イメージで、外部サービス（Node.js・外部 DB）を要さず単体で
# ビルド・起動できる。ビルドコンテキストはリポジトリの根:
#   docker build -f docker/ide/Dockerfile -t sigil-ide .
#   docker run --rm --init -p 127.0.0.1:8080:8080 -v "$PWD/specs:/workspace:ro" sigil-ide
# 許可ディレクトリは /workspace だけ。広い範囲は既定で許さない（明示のマウントが要る。マウントが無ければ空のディレクトリ）。

FROM rust:1-bookworm AS build
RUN rustup target add x86_64-unknown-linux-musl
WORKDIR /src
COPY . .
# musl の静的リンク（FROM scratch で動かすため。ADR 0035）。
RUN cargo build --release --locked --target x86_64-unknown-linux-musl
# 両方のクライアント（js・wasm）を、イメージのビルド時にキャッシュへ作る。実行時のイメージには Rust も Node.js も入れない。
RUN mkdir -p /out/workspace \
 && cp target/x86_64-unknown-linux-musl/release/sigil /out/sigil \
 && SIGIL_IDE_CACHE=/out/ide-cache /out/sigil ide --prepare

FROM scratch
COPY --from=build /out/sigil /sigil
COPY --from=build /out/ide-cache /ide-cache
COPY --from=build /out/workspace /workspace
# 非 root。キャッシュは作成済みで、実行時に書き込まない（読み取り専用の root でも動く）。
ENV SIGIL_IDE_CACHE=/ide-cache
EXPOSE 8080
USER 65532:65532
# --host 0.0.0.0 はコンテナ内の待ち受け。公開の範囲は `docker run -p` で決める（例: 127.0.0.1:8080:8080）。
ENTRYPOINT ["/sigil", "ide", "--host", "0.0.0.0", "--port", "8080", "--allow-dir", "/workspace"]
