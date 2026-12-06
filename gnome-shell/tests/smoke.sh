#!/usr/bin/env bash
# Run against a temporary GNOME Shell session and a simulated system bus.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/fg-shell.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT

export XDG_RUNTIME_DIR="$scratch/runtime"
export XDG_DATA_HOME="$scratch/data"
export XDG_CONFIG_HOME="$scratch/config"
export XDG_CACHE_HOME="$scratch/cache"
export GSETTINGS_BACKEND=keyfile
install -d -m 700 "$XDG_RUNTIME_DIR"

uuid=frameguin@valeronm.github.io
extension="$XDG_DATA_HOME/gnome-shell/extensions/$uuid"
mkdir -p "$extension"
cp "$root/metadata.json" "$extension/"
cp "$root/extension.js" "$extension/production.js"
cp "$root/tests/extension.js" "$extension/extension.js"

cat >"$scratch/dbus.conf" <<'EOF'
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow own="*"/>
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
  </policy>
</busconfig>
EOF

# These variables belong to the private session.
# shellcheck disable=SC2016
if dbus-run-session --config-file="$scratch/dbus.conf" -- bash -c '
    set -e
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
    gsettings set org.gnome.shell enabled-extensions "[\"$1\"]"
    timeout 15s gnome-shell --headless --wayland --no-x11 --virtual-monitor 1280x720
' _ "$uuid" >"$scratch/shell.log" 2>&1 || [[ $? == 124 ]]; then
    if grep 'FRAMEGUIN_TEST_PASS' "$scratch/shell.log"; then
        exit 0
    fi
fi

cat "$scratch/shell.log" >&2
exit 1
