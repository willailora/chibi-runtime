"""Time the two public analyze calls on the same corpus.

Build the release bench example first. Run this script with the pymecari
interpreter, passing the executable, model and sentence file, in that order.
"""
import os
from pathlib import Path
import subprocess
import sys
import time


def working_set(pid):
    if os.name != "nt":
        return
    import ctypes as c
    from ctypes import wintypes as w

    class Counters(c.Structure):
        _fields_ = [("size", w.DWORD), ("faults", w.DWORD),
                    ("peak", c.c_size_t), ("rss", c.c_size_t),
                    ("other", c.c_size_t * 6)]

    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = w.HANDLE
    handle = w.HANDLE(kernel.OpenProcess(0x0410, False, pid))
    if not handle:
        raise c.WinError(c.get_last_error())
    try:
        info = Counters()
        info.size = c.sizeof(info)
        if not kernel.K32GetProcessMemoryInfo(handle, c.byref(info), info.size):
            raise c.WinError(c.get_last_error())
        print(f"working_set_mib {info.rss / 2**20:.2f}", flush=True)
    finally:
        kernel.CloseHandle(handle)


def python_bench(model, corpus):
    import pymecari
    start = time.perf_counter()
    analyzer = pymecari.Analyzer("prons_pitch", model_path=model, offline=True)
    elapsed = time.perf_counter() - start
    print(os.getpid())
    print(f"load_ms {elapsed * 1000:.3f}", flush=True)
    input()
    with Path(corpus).open(encoding="utf-8") as f:
        texts = [line.rstrip("\r\n") for line in f if line.strip()]
    start = time.perf_counter()
    for text in texts:
        analyzer.analyze(text)
    elapsed = time.perf_counter() - start
    print(f"sentences {len(texts)} us_per_sentence {elapsed * 1e6 / len(texts):.3f}")


def measure(label, command):
    with subprocess.Popen(command, stdout=subprocess.PIPE, stdin=subprocess.PIPE,
                          text=True) as proc:
        pid = int(proc.stdout.readline()) if label == "pymecari" else proc.pid
        print(label, proc.stdout.readline().strip(), flush=True)
        working_set(pid)
        stdout, _ = proc.communicate("\n")
        if proc.returncode:
            raise subprocess.CalledProcessError(proc.returncode, command)
        print(label, stdout.strip(), flush=True)


if __name__ == "__main__":
    exe, model, corpus = sys.argv[1:]
    if exe == "--python":
        python_bench(model, corpus)
    else:
        measure("Rust", [str(Path(exe).resolve()), model, corpus, "--wait"])
        measure("pymecari", [sys.executable, __file__, "--python", model, corpus])
