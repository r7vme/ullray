#!/bin/bash

set -e
set -x

hash wg

ulimit -c unlimited

set +e
iptables -t nat -A POSTROUTING -s 192.168.255.0/24 -j MASQUERADE
ip addr add 192.168.255.1/24 dev lo
ip addr add 192.168.255.2/24 dev lo
ip rule add from 192.168.255.1 table 50001
ip rule add from 192.168.255.2 table 50002
set -e

ULLRAY_LOCAL_ENDPOINTS="192.168.255.1:50000,192.168.255.2:50000" \
ULLRAY_REMOTE_ENDPOINTS="100.100.100.100:50000" \
ULLRAY_LOG_FILE="/tmp/ullray.log" \
ULLRAY_LOG_LEVEL="trace" \
ULLRAY_THREADS=4 \
ullray-cli ullray
# wait tun device
timeout 3s bash -c "while ! ip link show dev ullray &>/dev/null ; do sleep 0.1; done"

# configure ip
ip addr add 10.5.0.2/24 dev ullray
ip link set mtu 1420 dev ullray
ip link set up dev ullray

# # apply the rest of configuration via wireguard API
wg setconf ullray /etc/ullray/ullray.conf
