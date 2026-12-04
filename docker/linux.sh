#!/bin/sh
# Inside the Linux container: copies the sources (mounted read-only on /src),
# installs the page's dependencies, then runs the given command.
#
#   docker run --rm -v "$PWD:/src:ro" \
#     -v little-box-target:/cache/target \
#     -v little-box-cargo:/usr/local/cargo/registry \
#     little-box-linux sh /src/docker/linux.sh <command>
set -e
mkdir -p /work
cd /src
tar --exclude=./node_modules --exclude=./dist --exclude=./releases \
    --exclude=./src-tauri/target --exclude=./.git -cf - . | tar -xf - -C /work
cd /work
pnpm install --frozen-lockfile --reporter=silent
exec "$@"
