#!/bin/bash
set -e

autostart(){
  for i in {1..120}; do
    MODEM_NUM=$(ip route show default | grep sim[0-9] | wc -l)
    [[ ${MODEM_NUM} == 4 ]] && break
    logger -t ullray-autostart "Waiting 4 modems to be up. Up ${MODEM_NUM} modems"
    sleep 5
  done
  logger -t ullray-autostart "All modems are up. Starting ULLRAY."
  # ssh r7vme@demo2.r7v.me "./stop.sh;./start.sh"
  /etc/init.d/ullray start
}

while true; do
  autostart
  logger -t ullray-autostart "Checking ULLRAY tunnel"
  fping -r 10 10.5.5.1 && break
  logger -t ullray-autostart "ULLRAY tunnel is down. Restarting..."
done
