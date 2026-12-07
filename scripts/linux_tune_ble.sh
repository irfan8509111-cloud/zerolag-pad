#!/usr/bin/env bash
set -euo pipefail

# ZeroLagPad Linux low-latency Bluetooth + /dev/uinput setup helper.
# Run with sudo: sudo ./scripts/linux_tune_ble.sh [hci0]

HCI_DEV="${1:-hci0}"
TARGET_USER="${SUDO_USER:-$USER}"

echo "[1/3] Loading uinput kernel module and configuring permissions..."
modprobe uinput

if ! getent group uinput >/dev/null 2>&1; then
    groupadd -r uinput
fi
usermod -aG uinput "$TARGET_USER"

cat >/etc/udev/rules.d/99-zerolag-uinput.rules <<'EOF'
KERNEL=="uinput", GROUP="uinput", MODE="0660", TAG+="uaccess"
EOF

udevadm control --reload-rules
udevadm trigger /dev/uinput || true

echo "[2/3] Checking BlueZ debugfs BLE timing parameters for ${HCI_DEV}..."
DBG_DIR="/sys/kernel/debug/bluetooth/${HCI_DEV}"
if [[ -d "$DBG_DIR" ]]; then
    # Units are 1.25ms steps: 6 * 1.25ms = 7.5ms (BLE spec minimum!)
    if [[ -w "${DBG_DIR}/conn_min_interval" ]]; then
        echo 6 > "${DBG_DIR}/conn_min_interval"
        echo 8 > "${DBG_DIR}/conn_max_interval"
        echo 0 > "${DBG_DIR}/conn_latency"
        echo 400 > "${DBG_DIR}/supervision_timeout"
        echo "  -> Tuned ${HCI_DEV}: min=7.5ms (6), max=10.0ms (8), latency=0, timeout=4000ms"
    else
        echo "  -> Debugfs entries not writable; skipping interval tuning."
    fi
else
    echo "  -> ${DBG_DIR} not found (debugfs may be unmounted or controller offline)."
fi

echo "[3/3] Done. If user '${TARGET_USER}' was newly added to group 'uinput', log out/in (or run 'newgrp uinput') before launching zerolag-host."
