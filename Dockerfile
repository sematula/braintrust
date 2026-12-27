# syntax=docker/dockerfile:1

FROM rust:1.94-bookworm AS ui-builder
RUN cargo install dioxus-cli --version 0.7.10 --locked
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY ui ./ui
COPY server ./server
WORKDIR /src/ui
RUN dx build --platform web --release

FROM rust:1.94-bookworm AS server-builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY ui ./ui
COPY server ./server
RUN cargo build -p braintrust_server --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=server-builder /src/target/release/braintrust_server-cli /usr/local/bin/braintrust_server-cli
COPY --from=server-builder /src/server/config ./config
COPY --from=ui-builder /src/target/dx/braintrust-ui/release/web/public ./ui/dist
ENV LOCO_ENV=production
ENV PORT=5150
EXPOSE 5150
CMD ["braintrust_server-cli", "start"]
