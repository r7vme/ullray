# OpenWRT setup

On OpenWRT router

```
opkg update
opkg install kmod-tun vim-full wireguard-tools rsync bash ip-full shadow-chsh kmod-usb-net-qmi-wwan uqmi luci-proto-qmi usb-modeswitch iptables iptables-mod-conntrack-extra iptables-mod-extra curl grep findutils-xargs coreutils-timeout
chsh -s /bin/bash
```

After installing packages reboot.

Setup LTE modems. Navigate to Network → Interfaces, then Add new interface… → Protocol : QMI, Interface: cdc-wdm0 . Enter your APN and select the IP type as instructed by the carrier. Assign the firewall zone (typically - “wan”).

Copy files to OpenWRT router (change IP address)

```
rsync misc/openwrt/ullray.sh root@192.168.2.1:/usr/bin
rsync misc/openwrt/ullray.env root@192.168.2.1:/etc/ullray/ullray.env
rsync misc/openwrt/ullray.conf root@192.168.2.1:/etc/ullray/ullray.conf
rsync misc/openwrt/ullray-service.sh root@192.168.2.1:/etc/init.d/ullray
```

Make sure ULLRAY server is started.

Start ULLRAY client

```
ullray.sh start
```

To start as a daemon

```
service ullray start
```

To enable on boot

```
service ullray enable
```
