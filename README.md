# Ullray - Ultra Low Latency Network Tunnel

## Overview

![](./doc/architecture.png)

![](./doc/latency.png)

Ullray is based on [BoringTun](https://github.com/cloudflare/boringtun) - user-space WireGuard implementation.

Ullray is not for production use, but rather working prototype quality.

Current version ONLY mirrors the traffic to all providers, but there is a WIP for ["smart link aggregation"](./doc/WIP_link_aggregation.md).

Ullray supports OpenWRT (see `./misc/openwrt`).

## Quick Start

Setup:

1. Stationary PC with public IP
2. Mobile PC with two LTE modems

Install WireGuard to both machines

```
sudo apt install wireguard -y
```

Build ullray and copy binary to both machines

```
cargo build --release
# copy target/release/ullray-cli to target machines
```

Cross-compiling for arm should be easy (2-3 commands), just google "rust cross-compilation".

Create `/etc/ullray/ullray.conf` based on `./misc/ullray.conf`. Replace keys with newly generated keys (see [WireGuard Quick Start](https://www.wireguard.com/quickstart/#key-generation)). Every machine should have own private key and own `ullray.conf`.

In `./misc/ullray-stationary-server.sh` replace `ULLRAY_LOCAL_ENDPOINTS` with correct local ips (can be multiple). Copy this script to stationary machine.

In `./misc/ullray-two-lte-modems.sh` replace `ULLRAY_LOCAL_ENDPOINTS` and `ULLRAY_REMOTE_ENDPOINTS`. `ULLRAY_REMOTE_ENDPOINTS` should be a public IP of the stationary machine.

Leave overlay IPs (`10.5.0.0/24`) as is, these IPs are IPs of the ullray tunnel.

After execution of configuration scripts, new tunnel device `ullray` should appear (check with `ip addr` command). One also should be able to `ping 10.5.0.2` from stationary machine and vice versa. Traffic will be mirrored to both LTE modems. One can use more LTE modems for more fault tolerance.

## TODO

- remove dead endpoints
