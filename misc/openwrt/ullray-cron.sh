#!/bin/bash

# todo find a way to avoid this
ip rule add from 192.168.100.1 table pbr_sim1 &>/dev/null
ip rule add from 192.168.100.2 table pbr_sim2 &>/dev/null
ip rule add from 192.168.100.3 table pbr_sim3 &>/dev/null
ip rule add from 192.168.100.4 table pbr_sim4 &>/dev/null
