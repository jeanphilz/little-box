#!/bin/sh
# To be run by `linux.sh`: tests on a virtual X server with a window manager.
set -e
export DISPLAY=:99 XDG_SESSION_TYPE=x11
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
sleep 2
openbox >/dev/null 2>&1 &
sleep 2
cd src-tauri
cargo test -p lb-linux --test x11 -- --ignored --nocapture
