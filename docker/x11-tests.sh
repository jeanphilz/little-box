#!/bin/sh
# To be run by `linux.sh` or CI: tests on a virtual X server with a window manager.
set -e
export DISPLAY=:99 XDG_SESSION_TYPE=x11

cleanup() {
  [ -n "${WM_PID:-}" ] && kill "$WM_PID" 2>/dev/null || true
  [ -n "${XVFB_PID:-}" ] && kill "$XVFB_PID" 2>/dev/null || true
}
trap cleanup EXIT

Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
XVFB_PID=$!

# Poll for X server readiness (up to 5s) instead of fixed sleeps.
i=0
until xdpyinfo -display :99 >/dev/null 2>&1; do
  i=$((i + 1))
  [ "$i" -ge 50 ] && { echo "Xvfb failed to start" >&2; exit 1; }
  sleep 0.1
done

openbox >/dev/null 2>&1 &
WM_PID=$!

i=0
until xprop -root _NET_SUPPORTING_WM_CHECK >/dev/null 2>&1; do
  i=$((i + 1))
  [ "$i" -ge 50 ] && { echo "openbox failed to start" >&2; exit 1; }
  sleep 0.1
done

cd src-tauri
if command -v cargo-nextest >/dev/null 2>&1; then
  cargo nextest run -p lb-linux --test x11 --profile ci --run-ignored ignored-only
else
  cargo test -p lb-linux --test x11 -- --ignored --nocapture
fi
