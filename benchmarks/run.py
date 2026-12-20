"""Compare Akrilogos, Rust, Go, Zig, and C runtime and footprint on Linux."""

import argparse
import ctypes
import json
import math
import os
from pathlib import Path
import platform
import random
import statistics
import subprocess
import tempfile
import time


BENCHMARKS = Path(__file__).resolve().parent
ROOT = BENCHMARKS.parent
CASES = ("prng", "search", "borrow_state", "tree_walk")
IMPLEMENTATIONS = ("Akrilogos", "Rust", "Go", "Zig", "C")
MAX_ROUNDS = (1 << 32) - 1
FOOTPRINT_ROUNDS = 250_000
BOOTSTRAP_RESAMPLES = 10_000

# Expected u32 results for the four kernels in CASES order.
VECTORS = (
    (0, 0, (0x00000000, 0x00000000, 0x9E3779B9, 0x00000000)),
    (0, 1, (0x3C6EF35F, 0x14DD4F84, 0x454021B1, 0x5516E1A3)),
    (MAX_ROUNDS, 16, (0x87303E4F, 0xDD0D1CC6, 0xED1FB7BF, 0x3C44BE8F)),
    (0x12345678, 129, (0x286CF637, 0x27BC5CE5, 0xA25B9A2E, 0x013F742F)),
    (0xFEDCBA98, 1025, (0x34EB2C57, 0x7C6DF322, 0x2469507D, 0x1F5DD8A7)),
)

# The first non-generic function is emitted as @ak.0. Keep the adapter in the
# emitted module so Clang can optimize through this call at -O3.
LLVM_ADAPTER = """
define i32 @akrilogos_benchmark(i32 %case, i32 %seed, i32 %rounds) {
entry:
  %checksum = call i32 @ak.0(i32 %case, i32 %seed, i32 %rounds)
  ret i32 %checksum
}
"""


def emit_kernel_ir(directory):
    build = subprocess.run(
        ["cargo", "build", "--release", "--locked", "--bin", "ak", "--message-format=json"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True,
    )
    compiler = None
    for line in build.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-message":
            print(message["message"]["rendered"] or "", end="")
        if message["reason"] == "compiler-artifact" and message["target"]["name"] == "ak":
            compiler = message["executable"] or compiler
    build.check_returncode()
    if compiler is None:
        raise RuntimeError("Cargo did not report the Akrilogos executable")

    ir = directory / "kernels.ll"
    subprocess.run(
        [compiler, "build", "--emit-llvm", BENCHMARKS / "kernels.ak", "-o", ir],
        cwd=ROOT, check=True,
    )
    with ir.open("a", encoding="utf-8") as output:
        output.write(LLVM_ADAPTER)
    return ir


def build_go(output, entry, *flags):
    subprocess.run(
        ["go", "build", *flags, "-o", output, BENCHMARKS / "go" / "kernels.go",
         BENCHMARKS / "go" / entry],
        env={**os.environ, "CGO_ENABLED": "1" if entry == "shared.go" else "0", "CC": "clang"},
        check=True,
    )


def build_zig(directory, command, output, *flags):
    subprocess.run(
        ["zig", command, "-O", "ReleaseFast", "-mcpu=native", "-fllvm",
         "--cache-dir", directory / "zig-cache", f"-femit-bin={output}",
         BENCHMARKS / "kernels.zig", *flags],
        check=True,
    )


def build_libraries(directory):
    ir = emit_kernel_ir(directory)
    akrilogos = directory / "libakrilogos_benchmark.so"
    rust = directory / "librust_benchmark.so"
    subprocess.run(
        ["clang", "-O3", "-march=native", "-fPIC", "-shared", "-Wno-override-module", "-x", "ir",
         ir, "-o", akrilogos],
        check=True,
    )
    subprocess.run(
        ["rustc", "--edition=2021", "--crate-type=cdylib", "-C", "opt-level=3", "-C", "target-cpu=native",
         "-C", "panic=abort", BENCHMARKS / "kernels.rs", "-o", rust],
        check=True,
    )
    go = directory / "libgo_benchmark.so"
    zig = directory / "libzig_benchmark.so"
    c = directory / "libc_benchmark.so"
    build_go(go, "shared.go", "-buildmode=c-shared")
    build_zig(directory, "build-lib", zig, "-dynamic", "-fPIC")
    subprocess.run(
        ["clang", "-O3", "-march=native", "-fPIC", "-shared", BENCHMARKS / "kernels.c", "-o", c],
        check=True,
    )
    return akrilogos, rust, go, zig, c


def build_executables(directory):
    ir = emit_kernel_ir(directory)
    akrilogos = directory / "akrilogos-benchmark"
    rust = directory / "rust-benchmark"
    driver = BENCHMARKS / "footprint.c"
    driver_object = directory / "driver.o"
    subprocess.run(
        ["clang", "-O3", "-march=native", "-Wno-override-module", driver, ir, "-o", akrilogos],
        check=True,
    )
    subprocess.run(
        ["clang", "-O3", "-march=native", "-DRUST_MAIN", "-c", driver, "-o", driver_object],
        check=True,
    )
    subprocess.run(
        ["rustc", "--edition=2021", "--cfg", "benchmark_footprint", "-C", "opt-level=3", "-C", "target-cpu=native",
         "-C", "panic=abort", "-C", "linker=clang", "-C", f"link-arg={driver_object}",
         BENCHMARKS / "kernels.rs", "-o", rust],
        check=True,
    )
    go = directory / "go-benchmark"
    zig = directory / "zig-benchmark"
    c = directory / "c-benchmark"
    build_go(go, "footprint.go", "-ldflags=-s -w")
    # Link Zig's object with the same system C driver and libc as Akrilogos and C.
    zig_object = directory / "zig-kernels.o"
    build_zig(directory, "build-obj", zig_object)
    for kernel, output in ((zig_object, zig), (BENCHMARKS / "kernels.c", c)):
        subprocess.run(["clang", "-O3", "-march=native", driver, kernel, "-o", output], check=True)
    executables = (akrilogos, rust, go, zig, c)
    subprocess.run(["strip", "--strip-all", *executables], check=True)
    return executables


def read_kib(path, field):
    for line in path.read_text().splitlines():
        if line.startswith(f"{field}:"):
            return int(line.split()[1])
    raise RuntimeError(f"{field} missing from {path}")


def run_executable(path, seed, rounds, measure_memory=False):
    with subprocess.Popen(
        [path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as process:
        process.stdin.write(f"{seed} {rounds}\n")
        process.stdin.flush()
        # The process flushes all checksums and waits for stdin to close.
        results = process.stdout.readline().split()
        if len(results) != len(CASES) or not all(result.isdecimal() for result in results):
            raise RuntimeError(f"{path.name} did not return all checksums: {results}")

        memory = ()
        if measure_memory:
            proc = Path("/proc") / str(process.pid)
            memory = (
                read_kib(proc / "status", "VmHWM"),
                read_kib(proc / "smaps_rollup", "Rss"),
            )
        process.communicate()
        if process.returncode != 0:
            raise RuntimeError(f"{path.name} exited with status {process.returncode}")
    return tuple(map(int, results)), memory


def report_footprint(executables, seed, samples, check_only):
    for name, executable in zip(IMPLEMENTATIONS, executables):
        for vector_seed, rounds, expected in VECTORS:
            actual, _ = run_executable(executable, vector_seed, rounds)
            for case_id, checksum in enumerate(actual):
                check_result(name, case_id, vector_seed, rounds, checksum, expected[case_id])
    print(f"Verified {len(VECTORS) * len(CASES)} expected checksums per executable.", flush=True)
    if check_only:
        return

    print(f"{platform.system()} {platform.machine()}, seed {seed:#010x}, "
          f"{FOOTPRINT_ROUNDS:,} rounds per workload, {samples} processes per implementation",
          flush=True)
    expected, _ = run_executable(executables[1], seed, FOOTPRINT_ROUNDS)
    print(f"{'implementation':<15} {'ELF bytes':>12} {'Peak RSS KiB':>14} "
          f"{'End RSS KiB':>13}", flush=True)
    for name, executable in zip(IMPLEMENTATIONS, executables):
        measurements = []
        for _ in range(samples):
            actual, memory = run_executable(executable, seed, FOOTPRINT_ROUNDS, measure_memory=True)
            for case_id, checksum in enumerate(actual):
                check_result(name, case_id, seed, FOOTPRINT_ROUNDS, checksum, expected[case_id])
            measurements.append(memory)
        peak, end = (statistics.median(values) for values in zip(*measurements))
        print(f"{name:<15} {executable.stat().st_size:>12,} {peak:>14,.0f} "
              f"{end:>13,.0f}", flush=True)


def load_kernel(path):
    kernel = ctypes.CDLL(str(path)).akrilogos_benchmark
    kernel.argtypes = (ctypes.c_uint32,) * 3
    kernel.restype = ctypes.c_uint32
    return kernel


def check_result(implementation, case_id, seed, rounds, actual, expected):
    if actual != expected:
        raise RuntimeError(
            f"{implementation}/{CASES[case_id]} with seed={seed:#010x}, rounds={rounds}: "
            f"expected {expected:#010x}, got {actual:#010x}"
        )


def verify(kernels):
    for seed, rounds, expected_results in VECTORS:
        for case_id, expected in enumerate(expected_results):
            for name, kernel in zip(IMPLEMENTATIONS, kernels):
                check_result(name, case_id, seed, rounds, kernel(case_id, seed, rounds), expected)
    print(f"Verified {len(VECTORS) * len(CASES)} expected checksums per implementation.", flush=True)


def timed_call(kernel, case_id, seed, rounds):
    start = time.perf_counter_ns()
    checksum = kernel(case_id, seed, rounds)
    return time.perf_counter_ns() - start, checksum


def calibrate(kernels, case_id, seed, target_ns):
    rounds = 4096
    while True:
        results = [timed_call(kernel, case_id, seed, rounds) for kernel in kernels]
        expected = results[1][1]  # Rust reference, checked against the fixed vectors.
        for name, (_, actual) in zip(IMPLEMENTATIONS, results):
            check_result(name, case_id, seed, rounds, actual, expected)
        # Target the slower implementation to bound time spent on each sample.
        elapsed = max(duration for duration, _ in results)
        if elapsed >= target_ns * 0.9 or rounds == MAX_ROUNDS:
            return rounds, expected
        scale = min(16, target_ns / max(elapsed, 1))
        rounds = min(MAX_ROUNDS, int(rounds * scale))


def measure(kernels, case_id, seed, rounds, checksum, samples):
    timings = [[] for _ in kernels]
    for sample in range(samples):
        # Rotate the starting implementation so each takes a turn at each position.
        for offset in range(len(kernels)):
            index = (sample + case_id + offset) % len(kernels)
            elapsed, actual = timed_call(kernels[index], case_id, seed, rounds)
            check_result(IMPLEMENTATIONS[index], case_id, seed, rounds, actual, checksum)
            timings[index].append(elapsed)
    return timings


def paired_ratio_interval(numerator, denominator, seed, resamples=BOOTSTRAP_RESAMPLES):
    """Return the median paired ratio and percentile bootstrap 95% interval."""
    ratios = [left / right for left, right in zip(numerator, denominator)]
    if len(ratios) < 2 or any(value <= 0 for value in ratios):
        raise ValueError("paired timings must contain at least two positive samples")
    rng = random.Random(seed)
    estimates = [
        statistics.median(ratios[rng.randrange(len(ratios))] for _ in ratios)
        for _ in range(resamples)
    ]
    estimates.sort()
    lower = estimates[int(0.025 * (resamples - 1))]
    upper = estimates[int(0.975 * (resamples - 1))]
    return statistics.median(ratios), lower, upper


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--samples", type=int, default=12, help="samples per implementation per workload")
    parser.add_argument("--target-ms", type=int, default=50, help="target duration of the slowest kernel")
    parser.add_argument("--seed", type=lambda value: int(value, 0), default=0x12345678)
    parser.add_argument("--check", action="store_true", help="build and verify fixed vectors without timing")
    parser.add_argument("--footprint", action="store_true", help="compare executable size and RSS")
    args = parser.parse_args()
    if platform.system() != "Linux":
        parser.error("this runner requires Linux")
    if args.samples < 2 or args.target_ms < 1 or not 0 <= args.seed <= MAX_ROUNDS:
        parser.error("require at least 2 samples, positive target-ms, and a u32 seed")

    with tempfile.TemporaryDirectory(prefix="akrilogos-benchmark-") as directory:
        directory = Path(directory)
        if args.footprint:
            report_footprint(build_executables(directory), args.seed, args.samples, args.check)
            return

        kernels = tuple(load_kernel(path) for path in build_libraries(directory))
        verify(kernels)
        if args.check:
            return

        print(f"{platform.system()} {platform.machine()}, seed {args.seed:#010x}, "
              f"{args.samples} samples per implementation", flush=True)
        columns = " ".join(f"{name + ' ms':>13}" for name in IMPLEMENTATIONS)
        print(f"{'workload':<14} {'rounds':>11} {columns} {'AK / Rust':>10} "
              f"{'paired 95% CI':>23} {'checksum':>12}", flush=True)
        workload_medians = []
        for case_id, name in enumerate(CASES):
            rounds, checksum = calibrate(kernels, case_id, args.seed, args.target_ms * 1_000_000)
            timings = measure(kernels, case_id, args.seed, rounds, checksum, args.samples)
            medians = [statistics.median(values) for values in timings]
            workload_medians.append(medians)
            times = " ".join(f"{median / 1e6:>13.3f}" for median in medians)
            ratio, lower, upper = paired_ratio_interval(
                timings[0], timings[1], args.seed ^ (case_id + 1)
            )
            interval = f"[{lower:.3f}, {upper:.3f}]x"
            print(f"{name:<14} {rounds:>11,} {times} "
                  f"{ratio:>9.3f}x {interval:>23} {checksum:>#12x}", flush=True)
        print("\nAkrilogos geometric-mean speedup over each implementation", flush=True)
        for implementation_index, implementation in enumerate(IMPLEMENTATIONS):
            ratios = [medians[implementation_index] / medians[0] for medians in workload_medians]
            speedup = math.exp(sum(math.log(ratio) for ratio in ratios) / len(ratios))
            print(f"{implementation:<15} {speedup:.3f}x", flush=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
