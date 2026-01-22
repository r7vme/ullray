use super::Error;
use crate::device::udp::UDPSocket;
use crate::noise::handshake::TimeStamper;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tai64::Tai64N;

pub type PathID = u8;

pub struct PathInfoHeader {
    pub path_id: u8,
    pub counter: u16,
    pub tx_timestamp: [u8; 12],
}

#[derive(Clone)]
pub struct PathStatsHeader {
    pub path_id: u8,
    pub throughput: u8,
    pub relative_latency: i8,
    pub loss: u8,
    pub last_pi_timestamp: [u8; 12],
}

#[derive(Clone)]
struct PathData {
    throughput: u64,
    lost_packets: u32,
    total_packets: u32,
    last_counter: u16,
    relative_latency_sec: f64,
    is_relative_latency_set: bool,
    first_timestamp: Tai64N,
    last_timestamp: Tai64N,
}

pub struct StatsAggregator {
    paths_data: RwLock<HashMap<PathID, PathData>>,
    dispatch_queue: RwLock<VecDeque<PathStatsHeader>>,
    stamper: TimeStamper,
    zero_time_offset_sec: RwLock<f64>,
    is_zero_time_offset_sec_set: AtomicBool,
}

// TODO(r7vme): meh
pub fn tai64n_zero() -> Tai64N {
    Tai64N::from_slice(&[0; 12]).unwrap()
}

impl Default for PathData {
    fn default() -> Self {
        PathData {
            throughput: 0,
            lost_packets: 0,
            total_packets: 0,
            last_counter: 0,
            relative_latency_sec: f64::INFINITY,
            is_relative_latency_set: false,
            first_timestamp: tai64n_zero(),
            last_timestamp: tai64n_zero(),
        }
    }
}

impl Default for StatsAggregator {
    fn default() -> Self {
        StatsAggregator {
            paths_data: RwLock::new(HashMap::new()),
            dispatch_queue: RwLock::new(VecDeque::new()),
            stamper: TimeStamper::new(),
            zero_time_offset_sec: RwLock::new(f64::INFINITY),
            is_zero_time_offset_sec_set: AtomicBool::new(false),
        }
    }
}

impl StatsAggregator {
    pub fn timer_tick(&self) {
        let mut headers = Vec::new();
        for (path_id, path_data) in self.paths_data.write().iter_mut() {
            if path_data.last_timestamp > path_data.first_timestamp
                && path_data.last_timestamp > tai64n_zero()
            {
                let period_sec = path_data
                    .last_timestamp
                    .duration_since(&path_data.first_timestamp)
                    .unwrap()
                    .as_secs_f64();
                // check for zero
                // in 100Kbps
                let throughput =
                    (10.0 * (path_data.throughput / 1_000_000) as f64 / period_sec) as u8;

                assert!(path_data.lost_packets < path_data.total_packets);
                let loss = 100.0 * (path_data.lost_packets as f32 / path_data.total_packets as f32);

                // latency of 1 means 10ms longer than latency of 0
                let relative_latency = (path_data.relative_latency_sec * 100.0) as i8;

                let header = PathStatsHeader {
                    path_id: *path_id,
                    throughput,
                    relative_latency,
                    loss: loss as u8,
                    last_pi_timestamp: path_data.last_timestamp.to_bytes(),
                };
                *path_data = PathData::default();

                headers.push(header);
            }
        }

        {
            let mut q = self.dispatch_queue.write();
            for header in headers {
                q.push_back(header);
            }
        }

        *self.zero_time_offset_sec.write() = f64::INFINITY;
        self.is_zero_time_offset_sec_set
            .store(false, Ordering::Relaxed);
    }

    pub fn next_for_dispatch(&self) -> Option<PathStatsHeader> {
        self.dispatch_queue.write().pop_front()
    }

    pub fn add_path_info_header(&self, header: PathInfoHeader, packet_size_bytes: usize) {
        let mut paths_data = self.paths_data.write();

        if !paths_data.contains_key(&header.path_id) {
            match paths_data.insert(header.path_id.to_owned(), PathData::default()) {
                Some(_) => (),
                None => (),
            }
        }

        let path_data = paths_data.get_mut(&header.path_id).unwrap();
        let tx_timestamp = match Tai64N::from_slice(&header.tx_timestamp) {
            Ok(t) => t,
            Err(_) => {
                tracing::error!("unable to decode timestamp");
                return;
            }
        };
        let now = Tai64N::from_slice(&self.stamper.stamp()).unwrap();
        {
            if !self.is_zero_time_offset_sec_set.load(Ordering::Relaxed) {
                *self.zero_time_offset_sec.write() = match tx_timestamp.duration_since(&now) {
                    Ok(offset) => offset.as_secs_f64(),
                    Err(offset) => -offset.as_secs_f64(),
                };
                self.is_zero_time_offset_sec_set
                    .store(true, Ordering::Relaxed);
            }
        }

        let is_initialized = path_data.first_timestamp != tai64n_zero();
        if is_initialized {
            // throughput
            if tx_timestamp > path_data.first_timestamp {
                path_data.throughput += 8 * packet_size_bytes as u64;
                if tx_timestamp > path_data.last_timestamp {
                    path_data.last_timestamp = tx_timestamp;
                }
            } else {
                // ignore packets from older windwow
            }

            // loss
            let expected_counter = path_data.last_counter.wrapping_add(1);
            let lost_packets = header.counter.wrapping_sub(expected_counter) as u32;
            // ignore out of order packages
            if lost_packets < u16::MAX as u32 {
                path_data.lost_packets += lost_packets;
                path_data.total_packets += lost_packets + 1;
                path_data.last_counter = header.counter;
            }

            // latency
            let tx_time_offset_sec = match now.duration_since(&tx_timestamp) {
                Ok(d) => d.as_secs_f64(),
                Err(d) => -d.as_secs_f64(),
            };
            let relative_latency_sec = tx_time_offset_sec + *self.zero_time_offset_sec.read();

            // average
            if !path_data.is_relative_latency_set {
                path_data.relative_latency_sec = relative_latency_sec;
                path_data.is_relative_latency_set = true;
            } else {
                let alpha = 0.1;
                path_data.relative_latency_sec =
                    alpha * relative_latency_sec + (1.0 - alpha) * path_data.relative_latency_sec;
            }
        } else {
            path_data.throughput = 0;
            path_data.lost_packets = 0;
            path_data.total_packets = 0;
            path_data.last_counter = header.counter;
            path_data.relative_latency_sec = f64::INFINITY;
            path_data.is_relative_latency_set = false;
            path_data.first_timestamp = tx_timestamp;
            path_data.last_timestamp = tai64n_zero();
        }
    }
}

struct Path {
    src: SocketAddr,
    dst: SocketAddr,
    udp_socket: Arc<UDPSocket>,
    tx_package_counter: u16,
}

pub struct Paths {
    paths: RwLock<Vec<Path>>,
    stamper: TimeStamper,
}

impl Default for Paths {
    fn default() -> Self {
        Paths {
            paths: RwLock::new(Vec::new()),
            stamper: TimeStamper::new(),
        }
    }
}

impl Paths {
    pub fn add(
        &self,
        src: SocketAddr,
        dst: SocketAddr,
        udp: Arc<UDPSocket>,
    ) -> Result<PathID, Error> {
        if self.is_exist(src, dst) {
            return Err(Error::PathExists);
        }

        let mut paths = self.paths.write();
        if paths.len() as u8 == PathID::max_value() {
            return Err(Error::MaxCapacityReached);
        }

        paths.push(Path {
            src,
            dst,
            udp_socket: udp,
            tx_package_counter: 0,
        });

        Ok((paths.len() - 1) as u8)
    }

    pub fn remove_all(&self) {
        self.paths
            .write()
            .drain(..)
            .for_each(|p| p.udp_socket.shutdown());
    }

    pub fn generate_path_info(&self, id: PathID) -> Option<PathInfoHeader> {
        match self.paths.write().get_mut(id as usize) {
            Some(path) => {
                path.tx_package_counter = path.tx_package_counter.wrapping_add(1);
                Some(PathInfoHeader {
                    path_id: id,
                    counter: path.tx_package_counter,
                    tx_timestamp: self.stamper.stamp(),
                })
            }
            None => None,
        }
    }

    fn is_exist(&self, src: SocketAddr, dst: SocketAddr) -> bool {
        self.paths
            .read()
            .iter()
            .any(|x| x.src == src && x.dst == dst)
    }

    pub fn get_udp_socket(&self, id: PathID) -> Option<Arc<UDPSocket>> {
        let paths = self.paths.read();
        match paths.get(id as usize) {
            Some(path) => Some(path.udp_socket.clone()),
            None => None,
        }
    }

    pub fn get_udp_sockets(&self) -> Vec<Arc<UDPSocket>> {
        self.paths
            .read()
            .iter()
            .map(|x| x.udp_socket.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test1() {
        let paths = Paths::default();
        let expected_ok = paths.add(
            "1.1.1.1:1".parse().unwrap(),
            "2.2.2.2:2".parse().unwrap(),
            Arc::new(UDPSocket::new().unwrap()),
        );
        let expected_err = paths.add(
            "1.1.1.1:1".parse().unwrap(),
            "2.2.2.2:2".parse().unwrap(),
            Arc::new(UDPSocket::new().unwrap()),
        );
        assert!(expected_ok.is_ok());
        assert!(expected_err.is_err());
    }
}
