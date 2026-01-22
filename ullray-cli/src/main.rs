// Copyright (c) 2019 Cloudflare, Inc. All rights reserved.
// SPDX-License-Identifier: BSD-3-Clause

use clap::{Arg, Command};
use coredump::register_panic_handler;
use daemonize::Daemonize;
use std::fs::File;
use std::net::SocketAddr;
use std::process::exit;
use tracing::Level;
use ullray::device::{DeviceConfig, DeviceHandle};

fn check_tun_name(_v: String) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        if ullray::device::tun::parse_utun_name(&_v).is_ok() {
            Ok(())
        } else {
            Err("Tunnel name must have the format 'utun[0-9]+', use 'utun' for automatic assignment".to_owned())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

fn main() {
    register_panic_handler().unwrap();
    let matches = Command::new("ullray")
        .version(env!("CARGO_PKG_VERSION"))
        .author("Vlad Krasnov <vlad@cloudflare.com>")
        .args(&[
            Arg::new("INTERFACE_NAME")
                .required(true)
                .takes_value(true)
                .validator(|tunname| check_tun_name(tunname.to_string()))
                .help("The name of the created interface"),
            Arg::new("threads")
                .takes_value(true)
                .long("threads")
                .short('t')
                .env("ULLRAY_THREADS")
                .help("Number of OS threads to use")
                .default_value("4"),
            Arg::new("verbosity")
                .takes_value(true)
                .long("verbosity")
                .short('v')
                .env("ULLRAY_LOG_LEVEL")
                .possible_values(&["error", "info", "debug", "trace"])
                .help("Log verbosity")
                .default_value("error"),
            Arg::new("uapi-fd")
                .long("uapi-fd")
                .env("ULLRAY_UAPI_FD")
                .help("File descriptor for the user API")
                .default_value("-1"),
            Arg::new("tun-fd")
                .long("tun-fd")
                .env("ULLRAY_TUN_FD")
                .help("File descriptor for an already-existing TUN device")
                .default_value("-1"),
            Arg::new("log")
                .takes_value(true)
                .long("log")
                .short('l')
                .env("ULLRAY_LOG_FILE")
                .help("Log file")
                .default_value("/tmp/ullray.out"),
            // TODO add back dropping sudo privileges
            Arg::new("disable-connected-udp")
                .long("disable-connected-udp")
                .help("Disable connected UDP sockets to each peer"),
            #[cfg(target_os = "linux")]
            Arg::new("disable-multi-queue")
                .long("disable-multi-queue")
                .help("Disable using multiple queues for the tunnel interface"),
            #[cfg(target_os = "linux")]
            Arg::new("local-endpoints")
                .long("local-endpoints")
                .env("ULLRAY_LOCAL_ENDPOINTS")
                .help("Local endpoints to use for multipath")
                .default_value(""),
            #[cfg(target_os = "linux")]
            Arg::new("remote-endpoints")
                .long("remote-endpoints")
                .env("ULLRAY_REMOTE_ENDPOINTS")
                .help("Remote endpoints to use for multipath")
                .default_value(""),
        ])
        .get_matches();

    #[cfg(target_os = "linux")]
    let uapi_fd: i32 = matches.value_of_t("uapi-fd").unwrap_or_else(|e| e.exit());
    let tun_fd: isize = matches.value_of_t("tun-fd").unwrap_or_else(|e| e.exit());
    let mut tun_name = matches.value_of("INTERFACE_NAME").unwrap();
    if tun_fd >= 0 {
        tun_name = matches.value_of("tun-fd").unwrap();
    }
    let n_threads: usize = matches.value_of_t("threads").unwrap_or_else(|e| e.exit());
    let log_level: Level = matches.value_of_t("verbosity").unwrap_or_else(|e| e.exit());

    let mut local_endpoints: Vec<SocketAddr> = vec![];
    {
        let param: String = matches
            .value_of_t("local-endpoints")
            .unwrap_or_else(|e| e.exit());
        if !param.is_empty() {
            for ep_str in param.split(",") {
                // TODO: do not panic
                local_endpoints.push(ep_str.parse().expect("unable to parse endpoint"));
            }
        } else {
            eprintln!("ULLRAY_LOCAL_ENDPOINTS is not set");
            exit(1);
        }
    }
    let mut remote_endpoints: Vec<SocketAddr> = vec![];
    {
        let param: String = matches
            .value_of_t("remote-endpoints")
            .unwrap_or_else(|e| e.exit());
        if !param.is_empty() {
            for ep_str in param.split(",") {
                // TODO: do not panic
                remote_endpoints.push(ep_str.parse().expect("unable to parse endpoint"));
            }
        }
    }
    // TODO: log to main log file
    let stdout = File::create("/tmp/daemon.out").unwrap();
    let stderr = File::create("/tmp/daemon.err").unwrap();
    let daemonize = Daemonize::new()
        .stdout(stdout)
        .stderr(stderr);
    daemonize.start().unwrap();

    let log = matches.value_of("log").unwrap();
    let log_file = File::create(&log).unwrap();
    let (non_blocking, _guard) = tracing_appender::non_blocking(log_file);
    tracing_subscriber::fmt()
        .with_thread_ids(true)
        .with_max_level(log_level)
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();

    let config = DeviceConfig {
        n_threads,
        #[cfg(target_os = "linux")]
        uapi_fd,
        #[cfg(target_os = "linux")]
        use_multi_queue: !matches.is_present("disable-multi-queue"),
        local_endpoints,
        remote_endpoints,
    };

    let mut device_handle: DeviceHandle = DeviceHandle::new(tun_name, config).unwrap();
    tracing::info!("ullray started successfully");
    device_handle.wait();
}
