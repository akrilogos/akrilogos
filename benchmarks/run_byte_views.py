"""Replay the Linux x86-64 split-and-add benchmark against C."""

import argparse
import ctypes
import hashlib
import json
import os
import platform
import random
import statistics
import subprocess
import tempfile
from pathlib import Path

from run import BENCHMARKS, ROOT


PROTOCOL = 1
CLANG_VERSION = "23.1.5"
SEED = 0xB17E
SAMPLES = 120
WARMUPS = 20
HALF = 1 << 19
ISA = "x86-64-v3"

ADAPTER = """
define i32 @ak_add_halves(ptr %data, i32 %length, i32 %at) {
entry:
  %data_view = insertvalue { ptr, i32 } poison, ptr %data, 0
  %view = insertvalue { ptr, i32 } %data_view, i32 %length, 1
  %ok = call i1 @ak.0({ ptr, i32 } %view, i32 %at)
  %result = zext i1 %ok to i32
  ret i32 %result
}
"""


def build(directory, clang, profile):
    build = subprocess.run(
        ["cargo", "build", "--release", "--locked", "--bin", "ak", "--message-format=json"],
        cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE,
    )
    compiler = next(
        message["executable"]
        for message in map(json.loads, build.stdout.splitlines())
        if message["reason"] == "compiler-artifact"
        and message["target"]["name"] == "ak" and message["executable"]
    )
    ir = directory / "byte_views.ll"
    subprocess.run(
        [compiler, "build", "--emit-llvm", BENCHMARKS / "byte_views.ak", "-o", ir],
        cwd=ROOT, check=True,
    )
    with ir.open("a", encoding="utf-8") as output:
        output.write(ADAPTER)

    flags = ["-O3" if profile == "release" else "-O0", f"-march={ISA}", "-fPIC"]
    objects = {}
    for name, source in (
        ("ak", ir),
        ("c", BENCHMARKS / "byte_views.c"),
        ("driver", BENCHMARKS / "byte_views_driver.c"),
        ("stdlib", ROOT / "stdlib/io.c"),
    ):
        obj = directory / f"{name}.o"
        subprocess.run([clang, *flags, "-Wno-override-module", "-c", source, "-o", obj], check=True)
        objects[name] = obj
        if name in ("ak", "c"):
            subprocess.run(
                [clang, *flags, "-Wno-override-module", "-S", "-emit-llvm", source,
                 "-o", directory / f"{name}.optimized.ll"],
                check=True,
            )
    library = directory / "byte_views.so"
    subprocess.run([clang, "-shared", *objects.values(), "-o", library], check=True)
    digests = {name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in objects.items()}
    digests["library"] = hashlib.sha256(library.read_bytes()).hexdigest()
    return ctypes.CDLL(str(library)), digests


class ByteView(ctypes.Structure):
    _fields_ = [("data", ctypes.c_void_p), ("length", ctypes.c_uint32)]


def run_cases(library, check_only):
    pointer, u32 = ctypes.c_void_p, ctypes.c_uint32
    kernel_type = ctypes.CFUNCTYPE(u32, pointer, u32, u32)
    kernels = [kernel_type((name, library)) for name in ("ak_add_halves", "c_add_halves")]

    library.ak_std_empty_byte_buffer.restype = pointer
    library.ak_std_system_allocator.restype = pointer
    library.ak_std_release_byte_buffer.argtypes = [pointer]
    library.ak_std_release_byte_buffer.restype = None
    library.ak_std_release_allocator.argtypes = [pointer]
    library.ak_std_release_allocator.restype = None
    library.ak_std_append_byte.argtypes = [ctypes.POINTER(pointer), ctypes.POINTER(pointer), u32]
    library.ak_std_append_byte.restype = u32
    library.ak_std_view_bytes_mut.argtypes = [ctypes.POINTER(pointer)]
    library.ak_std_view_bytes_mut.restype = ByteView
    library.time_add_halves.argtypes = [kernel_type, pointer, u32, ctypes.POINTER(u32)]
    library.time_add_halves.restype = ctypes.c_uint64

    allocator = pointer(library.ak_std_system_allocator())
    order = random.Random(SEED)
    status = u32()

    def replay(inputs, at, pairs, collect_timings=False):
        length = len(inputs)
        ok = at <= length and length - at == at
        expected = (
            bytes((a + b) & 255 for a, b in zip(inputs[:at], inputs[at:])) + inputs[at:]
            if ok else inputs
        )
        buffer = pointer(library.ak_std_empty_byte_buffer())
        try:
            for byte in inputs:
                if library.ak_std_append_byte(ctypes.byref(buffer), ctypes.byref(allocator), byte):
                    raise RuntimeError("could not prepare benchmark buffer")
            view = library.ak_std_view_bytes_mut(ctypes.byref(buffer))
            if view.length != length:
                raise RuntimeError("buffer adapter returned the wrong length")
            ratios = []
            for _ in range(pairs):
                measurements = [0, 0]
                for index in order.sample(range(len(kernels)), k=len(kernels)):
                    if length:
                        ctypes.memmove(view.data, inputs, length)
                    measurements[index] = library.time_add_halves(
                        kernels[index], buffer, at, ctypes.byref(status)
                    )
                    output = ctypes.string_at(view.data, length) if length else b""
                    if status.value != ok or output != expected:
                        raise RuntimeError(f"kernel {index} gave the wrong result for length={length}, at={at}")
                if collect_timings:
                    ratios.append(measurements[0] / measurements[1])
            return ratios
        finally:
            library.ak_std_release_byte_buffer(buffer)

    try:
        for inputs, at in (
            (b"", 0), (b"", 1), (b"\xff\x02", 1), (b"abc", 1),
            (b"abcd", 0), (b"abcd", 4), (b"abcd", 5), (b"abcd", (1 << 32) - 1),
        ):
            replay(inputs, at, 1)
        if check_only:
            return None
        inputs = random.Random(SEED).randbytes(2 * HALF)
        return replay(inputs, HALF, WARMUPS + SAMPLES, collect_timings=True)[WARMUPS:]
    finally:
        library.ak_std_release_allocator(allocator)


def summarize(ratios):
    bootstrap = random.Random(SEED)
    medians = sorted(statistics.median(bootstrap.choices(ratios, k=len(ratios))) for _ in range(10_000))
    median = statistics.median(ratios)
    lower, upper = medians[250], medians[9750]
    if lower > 1.0:
        decision = "fail"
    elif median <= 1.0 and upper <= 1.03:
        decision = "pass"
    else:
        decision = "insufficient evidence"
    return {"median_ak_over_c": median, "confidence_interval_95": [lower, upper], "decision": decision}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--profile", choices=("release", "debug"), default="release")
    parser.add_argument("--cpu", type=int)
    parser.add_argument("--artifacts", type=Path, help="Keep the binaries and optimized IR in this directory")
    parser.add_argument("--check", action="store_true", help="Run behavior cases only")
    args = parser.parse_args()
    version = subprocess.check_output([args.clang, "--version"], text=True).splitlines()[0]
    reported_version = version.split("clang version ")[-1].split()[0]
    if not args.check and reported_version != CLANG_VERSION:
        parser.error(f"timing protocol {PROTOCOL} requires Clang {CLANG_VERSION}")

    cpu = min(os.sched_getaffinity(0)) if args.cpu is None else args.cpu
    os.sched_setaffinity(0, {cpu})
    with tempfile.TemporaryDirectory() as scratch:
        directory = args.artifacts.resolve() if args.artifacts else Path(scratch)
        directory.mkdir(parents=True, exist_ok=True)
        library, digests = build(directory, args.clang, args.profile)
        ratios = run_cases(library, args.check)
    if ratios is None:
        print("Akrilogos and C passed the byte view behavior cases.")
        return
    model = next(line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                 if line.startswith("model name"))
    report = {
        "protocol": PROTOCOL, "clang": version, "platform": platform.platform(),
        "cpu": cpu, "cpu_model": model, "isa": ISA, "profile": args.profile,
        "length": 2 * HALF, "at": HALF, "seed": SEED, "warmup_pairs": WARMUPS,
        "sample_pairs": SAMPLES, "sha256": digests,
    }
    print(json.dumps({**report, **summarize(ratios)}, indent=2))


if __name__ == "__main__":
    main()
