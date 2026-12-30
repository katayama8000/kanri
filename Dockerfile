FROM rust:1.90-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY sql/create.sql sql/create.sql
COPY web/ web/
# Optimize the container binary for size while retaining panic unwinding.
RUN CARGO_PROFILE_RELEASE_OPT_LEVEL=s \
    CARGO_PROFILE_RELEASE_LTO=fat \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
    cargo build --locked --release -p kanri --features kanri-main/container-bind \
    && strip target/release/kanri \
    && mkdir /data

FROM scratch
COPY LICENSE /LICENSE
COPY --from=builder --chown=10001:10001 /data /data
COPY --from=builder /build/target/release/kanri /kanri
USER 10001:10001
ENV KANRI_DB_PATH=/data/kanri.sqlite3
ENTRYPOINT ["/kanri"]
