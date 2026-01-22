use crate::device::udp::UDPSocket;
use crate::scheduler::Error;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::convert::TryInto;
use std::net::SocketAddr;
use std::sync::Arc;

type NetworkPath = HashMap<(SocketAddr, SocketAddr), Arc<UDPSocket>>;

#[derive(Default)]
pub struct RedundantScheduler {
    paths: RwLock<NetworkPath>,
}

impl RedundantScheduler {
    pub fn send(&self, buf: &mut [u8]) {
        let packet_type = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if packet_type != super::DATA {
            return;
        }

        self.paths.read().values().for_each(|conn| {
            conn.write(buf);
        });
    }

    pub fn send_to_all(&self, buf: &[u8]) {
        self.paths.read().values().for_each(|conn| {
            conn.write(buf);
        });
    }

    pub fn add_path(
        &self,
        src: SocketAddr,
        dst: SocketAddr,
        conn: Arc<UDPSocket>,
    ) -> Result<(), Error> {
        self.paths.write().insert((src, dst), conn);
        Ok(())
    }

    pub fn udp_connections(&self) -> Vec<Arc<UDPSocket>> {
        // TODO(r7vme): can use iterator?
        let mut v: Vec<Arc<UDPSocket>> = Vec::new();
        self.paths
            .read()
            .values()
            .for_each(|conn| v.push(conn.clone()));
        v
    }

    pub fn extract_headers(&self, _buf: &[u8]) {}
    pub fn timer_tick(&self) {}
    pub fn shutdown_endpoints(&self) {}
}
