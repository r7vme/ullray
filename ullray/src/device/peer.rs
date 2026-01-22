// Copyright (c) 2019 Cloudflare, Inc. All rights reserved.
// SPDX-License-Identifier: BSD-3-Clause

use parking_lot::RwLock;

use std::collections::HashMap;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;

use crate::device::{AllowedIps, Error};
use crate::noise::{Tunn, TunnResult};

use crate::device::udp::UDPSocket;
use crate::scheduler::TrafficScheduler;

#[derive(Debug)]
pub struct Endpoint {
    pub src: SocketAddr,
    pub dst: SocketAddr,
    pub conn: Option<Arc<UDPSocket>>,
}

pub type EndpointMap = HashMap<(SocketAddr, SocketAddr), Endpoint>;

pub struct Peer {
    pub(crate) tunnel: Box<Tunn>, // The associated tunnel struct
    pub(crate) traffic_scheduler: Box<TrafficScheduler>,
    index: u32, // The index the tunnel uses
    disconnected_endpoints: RwLock<Vec<SocketAddr>>,
    allowed_ips: AllowedIps<()>,
    preshared_key: Option<[u8; 32]>,
}

#[derive(Debug)]
pub struct AllowedIP {
    pub addr: IpAddr,
    pub cidr: u8,
}

impl FromStr for AllowedIP {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let ip: Vec<&str> = s.split('/').collect();
        if ip.len() != 2 {
            return Err("Invalid IP format".to_owned());
        }

        let (addr, cidr) = (ip[0].parse::<IpAddr>(), ip[1].parse::<u8>());
        match (addr, cidr) {
            (Ok(addr @ IpAddr::V4(_)), Ok(cidr)) if cidr <= 32 => Ok(AllowedIP { addr, cidr }),
            (Ok(addr @ IpAddr::V6(_)), Ok(cidr)) if cidr <= 128 => Ok(AllowedIP { addr, cidr }),
            _ => Err("Invalid IP format".to_owned()),
        }
    }
}

impl Peer {
    pub fn new(
        tunnel: Box<Tunn>,
        index: u32,
        local_endpoints: &Vec<SocketAddr>,
        remote_endpoints: &Vec<SocketAddr>,
        allowed_ips: &[AllowedIP],
        preshared_key: Option<[u8; 32]>,
    ) -> Peer {
        let mut endpoints = HashMap::new();
        for local_ep in local_endpoints {
            for remote_ep in remote_endpoints {
                let key = (*local_ep, *remote_ep);
                let ep = Endpoint {
                    src: *local_ep,
                    dst: *remote_ep,
                    conn: None,
                };
                endpoints.insert(key, ep);
            }
        }
        Peer {
            tunnel,
            traffic_scheduler: Box::new(TrafficScheduler::default()),
            index,
            disconnected_endpoints: RwLock::new(remote_endpoints.clone()),
            allowed_ips: allowed_ips.iter().map(|ip| (ip, ())).collect(),
            preshared_key,
        }
    }

    pub fn update_timers<'a>(&self, dst: &'a mut [u8]) -> TunnResult<'a> {
        self.tunnel.update_timers(dst)
    }

    pub fn disconnected_endpoints(&self) -> parking_lot::RwLockReadGuard<'_, Vec<SocketAddr>> {
        self.disconnected_endpoints.read()
    }

    pub fn shutdown_endpoints(&self) {
        self.traffic_scheduler.shutdown_endpoints();
    }

    pub fn connect_endpoint(
        &self,
        src: SocketAddr,
        dst: SocketAddr,
        fwmark: Option<u32>,
    ) -> Result<Arc<UDPSocket>, Error> {
        let conn = create_udp_connection(src, dst, fwmark)?;
        self.traffic_scheduler.add_path(src, dst, conn.clone()).unwrap();
        self.disconnected_endpoints.write().retain(|&x| x != dst);
        Ok(conn)
    }

    pub fn is_allowed_ip<I: Into<IpAddr>>(&self, addr: I) -> bool {
        self.allowed_ips.find(addr.into()).is_some()
    }

    pub fn allowed_ips(&self) -> impl Iterator<Item = (IpAddr, u8)> + '_ {
        self.allowed_ips.iter().map(|(_, ip, cidr)| (ip, cidr))
    }

    pub fn time_since_last_handshake(&self) -> Option<std::time::Duration> {
        self.tunnel.time_since_last_handshake()
    }

    pub fn persistent_keepalive(&self) -> Option<u16> {
        self.tunnel.persistent_keepalive()
    }

    pub fn preshared_key(&self) -> Option<&[u8; 32]> {
        self.preshared_key.as_ref()
    }

    pub fn index(&self) -> u32 {
        self.index
    }
}

fn create_udp_connection(
    src: SocketAddr,
    dst: SocketAddr,
    fwmark: Option<u32>,
) -> Result<Arc<UDPSocket>, Error> {
    let udp_conn = Arc::new(match dst {
        addr @ SocketAddr::V4(_) => UDPSocket::new()?
            .set_non_blocking()?
            .set_reuse()?
            .bind(src.ip(), src.port())?
            .connect(&addr)?,
        SocketAddr::V6(_) => panic!("IPv6 not supported"),
    });

    if let Some(fwmark) = fwmark {
        udp_conn.set_fwmark(fwmark)?;
    }
    Ok(udp_conn)
}
