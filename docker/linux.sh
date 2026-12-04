#!/bin/sh
# Dans le conteneur Linux : copie les sources (montées en lecture seule dans
# /src), installe les dépendances de la page, puis lance la commande donnée.
#
#   docker run --rm -v "$PWD:/src:ro" \
#     -v little-box-target:/cache/target \
#     -v little-box-cargo:/usr/local/cargo/registry \
#     little-box-linux sh /src/docker/linux.sh <commande>
set -e
mkdir -p /work
cd /src
tar --exclude=./node_modules --exclude=./dist --exclude=./livrables \
    --exclude=./src-tauri/target --exclude=./.git -cf - . | tar -xf - -C /work
cd /work
pnpm install --frozen-lockfile --reporter=silent
exec "$@"
