#!/bin/sh
# Debian pre-removal hook: resume any processes paused by little-box before the
# binary is removed. Best-effort; never blocks package removal.
set -u

BIN="/usr/bin/little-box"
if [ ! -x "$BIN" ]; then
  exit 0
fi

for journal in /home/*/.config/com.little-box.app/memory.json /root/.config/com.little-box.app/memory.json; do
  [ -f "$journal" ] && [ ! -L "$journal" ] || continue
  home_dir="${journal%/.config/com.little-box.app/memory.json}"
  owner="$(stat -c '%U' "$journal" 2>/dev/null || true)"
  if [ "$owner" = "root" ] && [ "$home_dir" = "/root" ]; then
    HOME="/root" "$BIN" --resume-paused >/dev/null 2>&1 || true
  elif [ -n "$owner" ] && [ "$owner" != "UNKNOWN" ] && [ "$owner" != "root" ] && command -v su >/dev/null 2>&1; then
    su - "$owner" -s /bin/sh -c '/usr/bin/little-box --resume-paused' >/dev/null 2>&1 || true
  fi
done

exit 0
