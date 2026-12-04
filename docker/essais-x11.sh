#!/bin/sh
# À lancer par `linux.sh` : essais sur un serveur X virtuel avec un gestionnaire
# de fenêtres.
set -e
export DISPLAY=:99 XDG_SESSION_TYPE=x11
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
sleep 2
openbox >/dev/null 2>&1 &
sleep 2
cd src-tauri
cargo test -p lb-linux --test x11 -- --ignored --nocapture
