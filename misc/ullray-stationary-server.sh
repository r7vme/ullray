#!/bin/bash

set -e

hash wg

ulimit -c unlimited

ULLRAY_LOCAL_ENDPOINTS="192.168.1.12:50000" \
ULLRAY_REMOTE_ENDPOINTS="" \
ULLRAY_LOG_FILE="/tmp/ullray.log" \
ULLRAY_LOG_LEVEL="trace" \
ULLRAY_THREADS=4 \
ullray-cli ullray
# wait tun device
timeout 3s bash -c "while ! ip link show dev ullray &>/dev/null ; do sleep 0.1; done"

# configure ip
ip addr add 10.5.0.1/24 dev ullray
ip link set mtu 1420 dev ullray
ip link set up dev ullray

# # apply the rest of configuration via wireguard API
wg setconf ullray /etc/ullray/ullray.conf
