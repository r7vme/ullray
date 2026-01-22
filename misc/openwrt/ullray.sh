#!/bin/bash
#
# ULLRAY start/stop script for OpenWRT
#
# 1. start ullray tunnel with all LTE interfaces
# 2. configure default routing via ullray for lan network
set -e

fail()
{
  echo "error: $1"
  exit 1
}

required_pkg()
{
  opkg list-installed | grep -q $1 || (echo $1 not installed ; exit 1)
}

stop_ullray()
{
  set +e
  ip link del ullray
  # todo
  killall tail
  set -e
}

hash ubus
hash uci
required_pkg findutils-xargs
required_pkg grep
required_pkg coreutils-sleep
required_pkg coreutils-timeout
required_pkg wireguard-tools

if [[ $1 == "stop" ]];then
  stop_ullray
  exit 0
fi

if [[ $1 != "start" ]];then
  echo "Usage $0 [start|stop]"
  exit 1
fi

ip link show dev ullray &>/dev/null && (echo "ullray already started"; exit 1 )

test -f /etc/ullray/ullray.env || fail "/etc/ullray/ullray.env does not exist"
test -f /etc/ullray/ullray.conf || fail "/etc/ullray/ullray.conf does not exist"
. /etc/ullray/ullray.env
[ -z ${ULLRAY_REMOTE_ENDPOINTS+x} ] && fail "ULLRAY_REMOTE_ENDPOINTS is not set"
[ -z ${ULLRAY_LOG_FILE+x} ] && fail "ULLRAY_LOG_FILE is not set"
[ -z ${ULLRAY_LOG_LEVEL+x} ] && fail "ULLRAY_LOG_LEVEL is not set"
[ -z ${ULLRAY_THREADS+x} ] && fail "ULLRAY_THREADS is not set"

# create ullray interface and route table
grep -q "interface.*ullray" /etc/config/network || cat << EOF >> /etc/config/network
config interface 'ullray'
	option proto 'static'
	option ifname 'ullray'
	option ipaddr '10.5.5.2'
	option netmask '255.255.255.0'
	option mtu '1420'

config route 'ullray_default'
	option target '0.0.0.0/0'
	option interface 'ullray'
	option table '51820'

config rule
	option in 'lan'
	option lookup '51820'
EOF

# create ullray firewall zone
grep -q "name.*ullray" /etc/config/firewall || cat << EOF >> /etc/config/firewall
config zone
	option name 'ullray'
	option input 'ACCEPT'
	option output 'ACCEPT'
	option forward 'ACCEPT'
	option mtu_fix '1'
	list network 'ullray'

config forwarding
	option src 'ullray'
	option dest 'lan'

config forwarding
	option src 'lan'
	option dest 'ullray'
EOF
uci commit
reload_config

# use LTE modem addresses as ullray local endpoints
ULLRAY_LOCAL_ENDPOINTS="192.168.100.1:51820,192.168.100.2:51820,192.168.100.3:51820,192.168.100.4:51820"
for i in {1..4}; do
  ip rule add from 192.168.100.${i} table pbr_sim${i} || true
  ip rule show from 192.168.100.${i} || fail "unable to add routing rule"
done

# start ULLRAY
echo "Starting ULLRAY with local endpoints: $ULLRAY_LOCAL_ENDPOINTS"
ULLRAY_LOCAL_ENDPOINTS=${ULLRAY_LOCAL_ENDPOINTS} \
ULLRAY_REMOTE_ENDPOINTS=${ULLRAY_REMOTE_ENDPOINTS} \
ULLRAY_LOG_FILE=${ULLRAY_LOG_FILE} \
ULLRAY_LOG_LEVEL=${ULLRAY_LOG_LEVEL} \
ULLRAY_THREADS=${ULLRAY_THREADS} \
ullray-cli ullray
# wait tun device
timeout 3s bash -c "while ! ip link show dev ullray &>/dev/null ; do sleep 0.1; done"
# apply the rest of configuration via wireguard API
wg setconf ullray /etc/ullray/ullray.conf

if [[ $2 == "--as-service" ]]; then
  trap stop_ullray SIGINT SIGTERM
  tail -f ${ULLRAY_LOG_FILE} &
  wait $!
fi
