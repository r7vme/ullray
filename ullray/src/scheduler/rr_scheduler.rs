use crate::device::udp::UDPSocket;
use crate::scheduler::Error;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub type NetworkPath = HashMap<(SocketAddr, SocketAddr), Arc<UDPSocket>>;

#[derive(Default)]
pub struct RRScheduler {
    paths: RwLock<NetworkPath>,
    paths_index: RwLock<Vec<(SocketAddr, SocketAddr)>>,
    last_path: AtomicUsize,
}

impl RRScheduler {
    pub fn send(&self, buf: &[u8]) {
        if self.paths_index.read().len() > 0 {
            let mut current_channel = self.last_path.load(Ordering::Relaxed) + 1;
            if current_channel >= self.paths_index.read().len() {
                current_channel = 0;
            }
            match self.paths_index.read().get(current_channel) {
                Some(key) => match self.paths.read().get(key) {
                    Some(conn) => conn.write(buf),
                    None => panic!("channel not found"),
                },
                None => panic!("channel not found"),
            };
            self.last_path.store(current_channel, Ordering::Relaxed);
        }
    }

    pub fn send_to_all(&self, buf: &[u8]) {
        self.paths.read().values().for_each(|conn|{conn.write(buf);});
    }

    pub fn add_path(
        &self,
        src: SocketAddr,
        dst: SocketAddr,
        conn: Arc<UDPSocket>,
    ) -> Result<(), Error> {
        self.paths.write().insert((src, dst), conn);
        self.paths_index.write().push((src, dst));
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
}
