# Compile et teste little-box pour Linux. Ubuntu 22.04 : les paquets produits
# restent installables sur les versions plus récentes.
#
#   docker build -t little-box-linux -f docker/linux.Dockerfile docker
#
# Puis voir `docker/linux.sh`.
FROM node:24-bookworm-slim AS node

FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    CARGO_TARGET_DIR=/cache/target \
    PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    # Pas de FUSE dans un conteneur : les outils AppImage se décompressent.
    APPIMAGE_EXTRACT_AND_RUN=1

# Dépendances de Tauri, puis de quoi essayer l'application sans écran.
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl file patchelf pkg-config wget xdg-utils \
      libayatana-appindicator3-dev librsvg2-dev libssl-dev libwebkit2gtk-4.1-dev libxdo-dev \
      dbus-x11 fonts-dejavu-core imagemagick libglib2.0-bin openbox procps \
      x11-utils xauth xclip xdotool xvfb \
    && rm -rf /var/lib/apt/lists/*

COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && npm install --global pnpm@11.20.0 \
    && ln -sf ../lib/node_modules/pnpm/bin/pnpm.mjs /usr/local/bin/pnpm

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.100.0 -c clippy
