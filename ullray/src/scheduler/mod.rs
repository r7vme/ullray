pub mod rr_scheduler;
pub mod wrr_scheduler;
pub mod redundant_scheduler;
pub mod paths;

pub type StatsAggregator = paths::StatsAggregator;
// pub type TrafficScheduler = wrr_scheduler::WRRScheduler;
pub type TrafficScheduler = redundant_scheduler::RedundantScheduler;
// pub type TrafficScheduler = rr_scheduler::RRScheduler;

#[derive(Debug)]
pub enum Error {
    PathExists,
    MaxCapacityReached,
}

// TODO(r7vme): reuse from noise/mod.rs
type MessageType = u32;
const DATA: MessageType = 4;
