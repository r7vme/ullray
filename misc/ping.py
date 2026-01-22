#!/usr/bin/env python3

from pathlib import Path
from icmplib import async_ping
import asyncio
import time
import subprocess as sp
import datetime
import functools
import signal
import argparse


def get_datetime_now():
    return str(datetime.datetime.now()).replace(" ", "_").replace(".", "_")


def run_cmd(cmd):
    res = sp.run(cmd.split(), capture_output=True)
    assert res.returncode == 0
    return res.stdout


async def run_ping(source_ip, destination_ip, cwd):
    fname = f"{cwd}/ping_{source_ip}_{destination_ip}_{get_datetime_now()}"
    with Path(fname).open("w") as f:
        f.write("timestamp,latency\n")
        while True:
            start_ts = time.time()
            ts = datetime.datetime.now()
            d = await async_ping(
                destination_ip, count=1, source=source_ip, timeout=0.5, privileged=True
            )
            ping_time = time.time() - start_ts
            if d.is_alive:
                rtt = d.max_rtt
                f.write(f"{ts},{rtt}\n")
            else:
                # print(f"unable to ping from {source_ip}")
                f.write(f"{ts},500.0\n")
            await asyncio.sleep(1 - ping_time)


def handle_exit(tasks):
    [t.cancel() for t in tasks]


async def main(ping_pairs, cwd):
    tasks = []
    for p in ping_pairs:
        if p:
            tasks.append(asyncio.create_task(run_ping(*p, cwd)))

    loop = asyncio.get_event_loop()
    loop.add_signal_handler(signal.SIGINT, functools.partial(handle_exit, tasks))
    loop.add_signal_handler(signal.SIGTERM, functools.partial(handle_exit, tasks))
    try:
        await asyncio.gather(*tasks)
    except asyncio.CancelledError:
        pass


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--ping_pairs", default="")
    parser.add_argument("--output_dir", default=".")
    args = parser.parse_args()
    cwd = Path(args.output_dir)
    cwd.mkdir(parents=True, exist_ok=True)
    ping_pairs = ""
    if args.ping_pairs:
        ping_pairs = [p.split("-") for p in str(args.ping_pairs).split(",")]
    asyncio.run(main(ping_pairs, args.output_dir))
