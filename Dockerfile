FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
ARG BUILD_JOBS=2
RUN cargo build -j "$BUILD_JOBS" --locked --release --features server --bin website-feed-check-api && \
    strip target/release/website-feed-check-api

FROM scratch
ARG VERSION=dev
ARG REVISION=unknown
LABEL org.opencontainers.image.source="https://github.com/sametcn99/website-feed-check" \
      org.opencontainers.image.description="Discover RSS, Atom and JSON feeds over HTTP" \
      org.opencontainers.image.licenses="Unlicense" \
      org.opencontainers.image.version=$VERSION \
      org.opencontainers.image.revision=$REVISION
COPY --from=builder /build/target/release/website-feed-check-api /api
USER 65532:65532
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD ["/api", "healthcheck"]
ENTRYPOINT ["/api"]
