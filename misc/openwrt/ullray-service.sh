#!/bin/sh /etc/rc.common
# ULLRAY procd service for OpenWRT
USE_PROCD=1
START=95
STOP=01

start_service() {
    procd_open_instance
    procd_set_param command /usr/bin/ullray.sh start --as-service
    procd_set_param respawn
    procd_set_param stdout 1
    procd_set_param stderr 1
    procd_close_instance
}
