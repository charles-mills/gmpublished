"""Compare two Linux test executables using fresh processes and alternating order."""

import argparse
import json
import os
import statistics
import subprocess
import tempfile
import time
from pathlib import Path


def graphics_memory():
    """Return a per-PID GPU memory sampler for the first NVIDIA GPU."""
    import ctypes as c

    class Process(c.Structure):
        _fields_ = [
            ("pid", c.c_uint),
            ("bytes", c.c_ulonglong),
            ("gpu_instance", c.c_uint),
            ("compute_instance", c.c_uint),
        ]

    nvml = c.CDLL("libnvidia-ml.so.1")
    device = c.c_void_p()
    if nvml.nvmlInit_v2() or nvml.nvmlDeviceGetHandleByIndex_v2(0, c.byref(device)):
        raise RuntimeError("Cannot access NVIDIA GPU 0")

    def sample_pid(pid):
        processes = (Process * 256)()
        count = c.c_uint(len(processes))
        if nvml.nvmlDeviceGetGraphicsRunningProcesses_v3(
            device, c.byref(count), processes
        ):
            raise RuntimeError("NVML failed to list graphics processes")
        return sum(p.bytes for p in processes[: count.value] if p.pid == pid)

    return sample_pid


def sample(executable, scenario, loader, sampler):
    command = [
        str(executable.resolve()),
        "--exact",
        "media::thumbnail_demand::profile::scroll_profile",
        "--ignored",
        "--nocapture",
    ]
    if loader:
        command[:0] = [
            str(loader),
            "--library-path",
            os.pathsep.join(
                filter(
                    None,
                    [
                        str(loader.parent),
                        str(executable.resolve().parent),
                        os.getenv("LD_LIBRARY_PATH"),
                    ],
                )
            ),
        ]
    with tempfile.TemporaryFile(mode="w+") as output:
        with subprocess.Popen(
            command, env=dict(os.environ, THUMB_SCENARIO=scenario), stdout=output
        ) as child:
            peak = 0
            while True:
                pid, status, usage = os.wait4(child.pid, os.WNOHANG if sampler else 0)
                if pid:
                    break
                peak = max(peak, sampler(child.pid))
                time.sleep(0.005)
            child.returncode = os.waitstatus_to_exitcode(status)
        output.seek(0)
        log = output.read()
        if child.returncode:
            raise RuntimeError(log)
    _, marker, payload = log.partition("PROFILE ")
    if not marker:
        raise RuntimeError(f"Missing profile output from {executable}\n{log}")
    result = json.loads(payload.splitlines()[0])
    result["cpu_ms"] = (usage.ru_utime + usage.ru_stime) * 1000
    result["peak_rss_mib"] = usage.ru_maxrss / 1024
    if sampler:
        if not 0 < peak < 2**63:
            raise RuntimeError("No valid per-process graphics memory samples on GPU 0")
        result["sampled_gpu_mib"] = peak / 2**20
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument(
        "--loader", type=Path, help="Optional glibc loader for Nix builds"
    )
    parser.add_argument("--pairs", type=int, default=6)
    parser.add_argument(
        "--gpu", action="store_true", help="Run WGPU playback with NVML sampling"
    )
    args = parser.parse_args()
    sampler = graphics_memory() if args.gpu else None
    for scenario in ("gpu",) if args.gpu else ("hover", "auto", "stills"):
        samples = {"A": [], "B": []}
        binaries = {"A": args.baseline, "B": args.candidate}
        for pair in range(args.pairs):
            for variant in "AB" if pair % 2 == 0 else "BA":
                record = sample(binaries[variant], scenario, args.loader, sampler)
                samples[variant].append(record)
                print(json.dumps(dict(record, variant=variant, pair=pair)), flush=True)
        assert len({r["seen"] for group in samples.values() for r in group}) == 1
        for variant, rows in samples.items():
            values = {
                k: statistics.median(r[k] for r in rows) for k in rows[0] if k != "case"
            }
            print(
                json.dumps(
                    dict(values, variant=variant, case=scenario, summary="median")
                ),
                flush=True,
            )


if __name__ == "__main__":
    main()
