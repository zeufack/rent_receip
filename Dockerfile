# syntax=docker/dockerfile:1
#
# Production image: the web interface and the API in one small container.
# Build with ./scripts/docker-build.sh (tags the image with the app version),
# run with `docker compose up -d`. See the "Docker" section of the README.

# --- 1. Web interface ---------------------------------------------------
FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

# --- 2. Binary (embeds web/dist through build.rs) -----------------------
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
    && install -D target/release/rent-receip /out/rent-receip
# Mount point for the data volume, owned by the runtime user.
RUN install -d -o 65532 -g 65532 /out/data

# --- 3. Runtime: no shell, no package manager ---------------------------
FROM gcr.io/distroless/cc-debian12:nonroot
ARG VERSION=dev
ARG REVISION=unknown
LABEL org.opencontainers.image.title="rent-receip" \
      org.opencontainers.image.description="Quittances de loyer : interface web et API locales" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.source="https://github.com/zeufack/rent_receip" \
      org.opencontainers.image.licenses="MIT"

COPY --from=build /out/rent-receip /usr/local/bin/rent-receip
COPY --from=build --chown=65532:65532 /out/data /data

# Database, backups and migration copies all live in /data.
ENV RENT_RECEIP_HOME=/data \
    TZ=Europe/Paris
VOLUME ["/data"]
EXPOSE 8080
USER nonroot

ENTRYPOINT ["rent-receip"]
# 0.0.0.0 is needed inside the container; publish the port on 127.0.0.1
# only (compose.yaml does), since the API has no authentication.
CMD ["serve", "--bind", "0.0.0.0", "--port", "8080"]
