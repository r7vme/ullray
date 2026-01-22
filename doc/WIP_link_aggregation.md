# Ullray - Ultra Low Latency Network Tunnel

## Overview

ullray is a secure L3 tunnel with multipath capabilities. Main aim is to achieve
ultra low latency and realiable communication over wireless networks (e.g. LTE).

ullray consists of two parts:

1. Secure data flow
2. Multipath traffic scheduling

Secure data flow has two main goals:

1. Make communication secure
2. Make package identification independent of IP address

Secure data flow goals are achieved by using an industry standard VPN protocol - WireGuard (r).
For details, read Wireguard [whitepaper](https://www.wireguard.com/papers/wireguard.pdf).

Multipath traffic scheduling is responsible for scheduling traffic across multiple paths
to achieve requested quality of service.

## Multipath Traffic Scheduling

Multipath traffic scheduling (MTS) consists following components:

1. Congestion controller
2. Packet scheduler

Congestion controller answers yes or no the question: `Is this packet allowed to be sent via this path now?`

Packet scheduler answers another question: `Which path should I send this package to achieve requested QoS?`

## Congestion controller

TBD

## Packet Scheduler

TBD. Round-Robin with latency and loss threashold

## Monitoring Protocol

In order to get information about path performance without generating any service traffic,
following monitoring protocol proposed.

Wireguard Transport Data header is extended with extra fields that are split into two parts. The first part will serve as input data to calculate real-time statistics for the path. The second will contain calculated real-time statistics.

- Wireguard standard header - 12 bytes
  - type - 1 byte
  - reserved - 3 bytes
  - counter - 8 bytes
- Path info - 16 bytes
  - path_id - 1 byte - (4 bit source, 4 bit destination)
  - path_counter - 2 bytes - [0, 65535]
  - reserved - 1 byte
  - transmission timestamp - 12 bytes - TAI64N
- Path statistics (piggyback) - 16 bytes
  - path_id - 1 byte
  - throughput - 1 byte - [0, 255]
  - relative latency - 1 byte - [-128, 127]
  - loss - 1 byte - [0, 255]
  - last path info timestamp - 12 bytes - TAI64N

#### throughput

throughput - 1 byte - [0, 255]

Initial version in Mbits.

Optionally may use following formula

tp = 10 \* log2(tp_kbps + 1)

1Mbps - 30Mbps -> 100 - 149 -> 50 discrete values

For example

- 0Kbps is 0
- 100Kbps is 67
- 1Mbps is 100
- 3Mbps is 116
- 10Mbps is 132
- 30Mbps is 149
- 100Mbps is 166
- 300Mbps is 182
- 1Gbps is 199
- 40Gbps is 253

#### relative latency

Compute `clock_offset` for some amount of packages received via different paths

```
clock_offset = transmision_time_remote - reception_time_local
```

Compute `clock_offset_avg` (or zero point) as average of all `clock_offset`'s.

```
latency_relative_ms = reception_time_local - (transmision_time_remote - clock_offset_avg)
```

All values above in milliseconds. Scale value to 5 milliseconds precision.

```
latency_relative = latency_relative_ms / 5
```

Final value will be integer in range [-128, 127].

For example, relativce latencies

- Path 1 -> 0
- Path 2 -> -100
- Path 3 -> -50
- Path 4 -> 30

means that Path 2 is the fastest path and difference with slowest path (Path 4) is 650 milliseconds (130 \* 5). This is enough to make scheduling decisions and e.g. reject path 1 and 4, because they are much slower (500+ms).

#### loss

loss - 1 byte - [0, 255] ratio

0% loss - 0
50% loss - ~128
100% loss - 255

## Classes

@startuml

struct Device {
queue
peers
iface
}

struct Peer {
tunnel
endpoints
}

struct Endpoint {
src
dst
conn
}

struct Tunn {}
note right: ullray tunnel

struct TunSocket {}
note top: Linux tun iface

struct EventPoll {}

struct PacketScheduler {
send(packet)
update_path_state(state)
}

Device _-- Peer
Device _-- EventPoll
Device _-- TunSocket
Peer _-- Endpoint
Peer \*-- Tunn

@enduml

## TODO

- remove dead endpoints

## Useful Links

- [Wireguard whitepaper](https://www.wireguard.com/papers/wireguard.pdf)
- [Poster: Multipath Extensions for Wireguard](https://dl.ifip.org/db/conf/networking/networking2021/1570719654.pdf)
- [IETF Draft: Multipath schedulers](https://www.ietf.org/archive/id/draft-bonaventure-iccrg-schedulers-02.html)
