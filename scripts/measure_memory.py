"""Measure this project's hidden native executable on Windows (Python 3.10+)."""

import argparse
import ctypes as c
import pathlib
import statistics
import subprocess
import time


class Counters(c.Structure):
    _fields_ = [("cb", c.c_uint32), ("faults", c.c_uint32)] + [
        (name, c.c_size_t)
        for name in (
            "peak ws peak_paged paged peak_nonpaged nonpaged pagefile peak_pagefile "
            "commit private_ws shared_commit"
        ).split()
    ]


def measure(exe, seconds, dummy):
    get_info = c.WinDLL("kernel32", use_last_error=True).K32GetProcessMemoryInfo
    get_info.argtypes = [c.c_void_p, c.POINTER(Counters), c.c_uint32]
    get_info.restype = c.c_int
    args = [str(exe)]
    if exe.name.lower() == "probe.exe":
        args += [str(seconds + 1)]
    else:
        args += ["--probe", "--exit-after", str(seconds + 1)]
    if dummy:
        args += ["--dummy"]
    points = []
    with subprocess.Popen(args, creationflags=subprocess.CREATE_NO_WINDOW) as proc:
        start = time.monotonic()
        for sec in range(1, seconds + 1):
            time.sleep(max(0, start + sec - time.monotonic()))
            if proc.poll() is not None:
                raise RuntimeError(f"Premature exit ({proc.returncode})")
            m = Counters()
            m.cb = c.sizeof(m)
            if not get_info(int(proc._handle), c.byref(m), m.cb):
                raise c.WinError(c.get_last_error())
            if sec > 3:
                points.append((m.private_ws, m.ws, m.commit, m.peak))
        if proc.wait(timeout=10):
            raise RuntimeError(f"Probe failed ({proc.returncode})")
    print(f"{exe.name}, {'dummy' if dummy else 'GSMTC'}, n={len(points)}")
    for name, samples in zip(("private_ws", "ws", "commit", "peak_ws"), zip(*points)):
        value = max(samples) if name == "peak_ws" else statistics.median(samples)
        print(f"  {name} {value / 1048576:.2f} MiB")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=pathlib.Path)
    parser.add_argument("--seconds", type=int, default=20)
    parser.add_argument("--dummy", action="store_true")
    opts = parser.parse_args()
    if not 5 <= opts.seconds <= 599:
        parser.error("Use 5–599 seconds.")
    measure(opts.exe.resolve(strict=True), opts.seconds, opts.dummy)
