use crate::device::udp::UDPSocket;
use crate::scheduler::paths::tai64n_zero;
use crate::scheduler::paths::PathID;
use crate::scheduler::paths::Paths;
use crate::scheduler::paths::StatsAggregator;
use crate::scheduler::Error;
use parking_lot::RwLock;
use std::convert::TryInto;
use std::net::SocketAddr;
use std::sync::atomic::AtomicU8;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tai64::Tai64N;

use super::paths::PathInfoHeader;
use super::paths::PathStatsHeader;

pub struct WRRScheduler {
    paths: Paths,
    curr_path_id: AtomicU8,
    curr_weight: AtomicU8,
    weights: RwLock<Vec<u8>>,
    throughputs: RwLock<Vec<u8>>,
    latencies: RwLock<Vec<i8>>,
    stats_aggregator: Box<StatsAggregator>,
}

impl Default for WRRScheduler {
    fn default() -> Self {
        WRRScheduler {
            paths: Paths::default(),
            curr_path_id: AtomicU8::new(0),
            curr_weight: AtomicU8::new(1),
            weights: RwLock::new(Vec::new()),
            throughputs: RwLock::new(Vec::new()),
            latencies: RwLock::new(Vec::new()),
            stats_aggregator: Box::new(StatsAggregator::default()),
        }
    }
}

impl WRRScheduler {
    fn next_path(&self) -> Option<PathID> {
        let mut curr_path_id = self.curr_path_id.load(Ordering::Relaxed);
        let mut curr_weight = self.curr_weight.load(Ordering::Relaxed);

        let weights = self.weights.read();
        if weights.len() == 0 {
            return None;
        }

        loop {
            for weight in curr_weight..=u8::max_value() {
                for path_id in curr_path_id..weights.len() as u8 {
                    let path_weight = match weights.get(path_id as usize) {
                        Some(w) => w.to_owned(),
                        None => panic!(),
                    };

                    if path_weight >= weight {
                        let mut next_path_id = path_id + 1;
                        let mut next_weight = weight;
                        let last_path = weights.len() - 1;
                        if path_id == last_path as u8 {
                            next_weight += 1;
                            next_path_id = 0;
                        }

                        self.curr_path_id.store(next_path_id, Ordering::Relaxed);
                        self.curr_weight.store(next_weight, Ordering::Relaxed);
                        // tracing::trace!(message = "wrr", path_id, path_weight);
                        return Some(path_id);
                    }
                }
                curr_path_id = 0;
            }
            curr_weight = 1;
        }
    }

    pub fn send(&self, buf: &mut [u8]) -> usize {
        let packet_type = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if packet_type != super::DATA {
            tracing::trace!("not data packet");
            return 0;
        }

        let path_id = match self.next_path() {
            Some(path_id) => path_id,
            None => {
                tracing::error!("can not determine path");
                return 0;
            }
        };

        {
            let (_header_wireguard, rest) = buf.split_at_mut(16);
            let (header_pi_path_id, rest) = rest.split_at_mut(1);
            let (header_pi_path_counter, rest) = rest.split_at_mut(2);
            let (_header_pi_reserved, rest) = rest.split_at_mut(1);
            let (header_pi_tx_timestamp, rest) = rest.split_at_mut(12);
            let (header_ps_path_id, rest) = rest.split_at_mut(1);
            let (header_ps_throughput, rest) = rest.split_at_mut(1);
            let (header_ps_relative_latency, rest) = rest.split_at_mut(1);
            let (header_ps_loss, rest) = rest.split_at_mut(1);
            let (header_ps_last_pi_timestamp, _) = rest.split_at_mut(12);

            // header path info
            match self.paths.generate_path_info(path_id) {
                Some(path_info) => {
                    header_pi_path_id.copy_from_slice(&path_info.path_id.to_le_bytes());
                    header_pi_path_counter.copy_from_slice(&path_info.counter.to_le_bytes());
                    header_pi_tx_timestamp.copy_from_slice(&path_info.tx_timestamp);
                }
                None => {
                    tracing::trace!("unable to generate path info");
                    return 0;
                }
            };
            // header path statistics
            match self.stats_aggregator.next_for_dispatch() {
                Some(path_stats) => {
                    header_ps_path_id.copy_from_slice(&path_stats.path_id.to_le_bytes());
                    header_ps_throughput.copy_from_slice(&path_stats.throughput.to_le_bytes());
                    header_ps_relative_latency
                        .copy_from_slice(&path_stats.relative_latency.to_le_bytes());
                    header_ps_loss.copy_from_slice(&path_stats.loss.to_le_bytes());
                    header_ps_last_pi_timestamp.copy_from_slice(&path_stats.last_pi_timestamp);
                }
                None => (),
            };
        }

        match self.paths.get_udp_socket(path_id) {
            Some(udp_socket) => udp_socket.write(buf),
            None => 0,
        }
    }

    pub fn send_to_all(&self, buf: &[u8]) {
        let packet_type = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if packet_type == super::DATA {
            tracing::trace!("Unexpected data packet");
        }
        self.paths.get_udp_sockets().iter().for_each(|conn| {
            conn.write(buf);
        });
    }

    pub fn extract_headers(&self, buf: &[u8]) {
        let packet_type = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if packet_type != super::DATA {
            tracing::trace!("not a data packet");
            return;
        }

        let path_info = PathInfoHeader {
            path_id: u8::from_le_bytes(buf[16..17].try_into().unwrap()),
            counter: u16::from_le_bytes(buf[17..19].try_into().unwrap()),
            tx_timestamp: buf[20..32].try_into().unwrap(),
        };

        let path_stats = PathStatsHeader {
            path_id: u8::from_le_bytes(buf[32..33].try_into().unwrap()),
            throughput: u8::from_le_bytes(buf[33..34].try_into().unwrap()),
            relative_latency: i8::from_le_bytes(buf[34..35].try_into().unwrap()),
            loss: u8::from_le_bytes(buf[35..36].try_into().unwrap()),
            last_pi_timestamp: buf[36..48].try_into().unwrap(),
        };

        match Tai64N::from_slice(&path_stats.last_pi_timestamp) {
            Ok(ts) => {
                if ts > tai64n_zero() {
                    {
                        let mut t = path_stats.throughput;
                        if t == 0 {
                            t = 1;
                        }
                        let mut throughputs = self.throughputs.write();
                        match throughputs.get_mut(path_stats.path_id as usize) {
                            Some(w) => *w = t,
                            None => return,
                        };
                        let mut latencies = self.latencies.write();
                        match latencies.get_mut(path_stats.path_id as usize) {
                            Some(l) => *l = path_stats.relative_latency,
                            None => return,
                        };
                        let weights = self.weights.read();
                        let w1 = match weights.get(path_stats.path_id as usize) {
                            Some(w) => w,
                            None => return,
                        };
                        tracing::trace!(
                            message = "new weight",
                            path_id = path_stats.path_id,
                            throughput = t,
                            loss = path_stats.loss,
                            relative_latency = path_stats.relative_latency,
                            weight = w1,
                        );
                    }
                }
            }
            Err(_) => (),
        }

        // find greatest common divisor
        // let mut gcd = 1u8;
        // {
        //     let throughputs = self.throughputs.read();
        //     for n in throughputs.iter() {
        //         for m in throughputs.iter() {
        //             if n != m {
        //                 let current = binary_u8(n.to_owned(), m.to_owned());
        //                 if current > gcd {
        //                     gcd = current;
        //                 }
        //             }
        //         }
        //     }
        // }

        // update weights
        {
            let mut index_of_min = 0;
            let mut min_latency = 127i8;
            for (i, l) in self.latencies.read().iter().enumerate() {
                if l < &min_latency {
                    min_latency = *l;
                    index_of_min = i;
                }
            }

            let throughputs = self.throughputs.read();
            let mut weights = self.weights.write();

            for (i, weight) in weights.iter_mut().enumerate() {
                match throughputs.get(i) {
                    Some(throughput) => {
                        if i == index_of_min {
                            *weight = throughput + 10;
                        } else {
                            *weight = *throughput;
                        }
                    }
                    None => panic!("something went wrong"),
                }
            }
        }

        self.stats_aggregator
            .add_path_info_header(path_info, buf.len())
    }

    pub fn add_path(
        &self,
        src: SocketAddr,
        dst: SocketAddr,
        conn: Arc<UDPSocket>,
    ) -> Result<(), Error> {
        self.paths.add(src, dst, conn).unwrap();
        // let s1: SocketAddr = "10.1.1.1:51820".parse().unwrap();
        // if s1 == src {
        //     self.weights.write().push(100);
        // } else {
        //     self.weights.write().push(50);
        // }
        self.weights.write().push(1);
        self.throughputs.write().push(1);
        self.latencies.write().push(0);
        Ok(())
    }

    pub fn shutdown_endpoints(&self) {
        self.paths.remove_all();
    }

    pub fn udp_connections(&self) -> Vec<Arc<UDPSocket>> {
        self.paths.get_udp_sockets()
    }

    pub fn timer_tick(&self) {
        self.stats_aggregator.timer_tick()
    }
}
