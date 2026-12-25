# The server with the built UI, in one image.

FROM node:24.24.0-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6 AS ui
WORKDIR /ui
COPY ui/package.json ui/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY ui/ ./
RUN npm run build

FROM rust:1.99.1-trixie@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY server server
COPY sign-in sign-in
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=kvittert-target,target=/src/target \
    touch server/src/main.rs server/src/lib.rs sign-in/src/lib.rs \
    && cargo build --locked --release \
    && cp target/release/kvittert /kvittert

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
COPY --from=build /kvittert /kvittert
COPY --from=ui /ui/dist /ui
ENV KVITTERT_LISTEN=0.0.0.0:8080 KVITTERT_UI_DIR=/ui
EXPOSE 8080
HEALTHCHECK --interval=5s --timeout=6s --start-period=30s --start-interval=1s --retries=3 \
    CMD ["/kvittert", "health"]
ENTRYPOINT ["/kvittert"]
