"""Compare task polling with an equivalent C state machine."""

import argparse
import hashlib
from pathlib import Path
import random
import statistics
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "benchmarks" / "tasks.ak"
CLANG_VERSION = "23.1.5"
SEED = 0x7A5C


def run(compiler, clang, samples, warmups, profile):
    version = subprocess.check_output([clang, "--version"], text=True).splitlines()[0]
    if f"clang version {CLANG_VERSION}" not in version.split(" (", 1)[0]:
        raise SystemExit(f"Expected Clang {CLANG_VERSION}, found {version}")

    with tempfile.TemporaryDirectory(prefix="ak-tasks-") as temporary:
        directory = Path(temporary)
        ir = directory / "tasks.ll"
        subprocess.run([compiler, "build", "--emit-llvm", SOURCE, "-o", ir], check=True)

        optimization = "-O3" if profile == "release" else "-O0"
        objects = {}
        for name, source in (
            ("ak", ir),
            ("c", SOURCE.with_suffix(".c")),
            ("runtime", ROOT / "stdlib" / "task.c"),
        ):
            obj = directory / f"{name}.o"
            subprocess.run(
                [clang, "-Wno-override-module", optimization, "-fstack-usage",
                 "-c", source, "-o", obj],
                check=True,
            )
            objects[name] = obj
        binaries = {}
        for name in ("ak", "c"):
            binary = directory / f"tasks-{name}"
            subprocess.run([clang, objects[name], objects["runtime"], "-o", binary], check=True)
            binaries[name] = binary

        order = random.Random(SEED)
        ratios = []
        samples_ns = {"ak": [], "c": []}
        for index in range(warmups + samples):
            elapsed = {}
            for name in order.sample(list(binaries), k=2):
                start = time.perf_counter_ns()
                subprocess.run([binaries[name]], check=True)
                elapsed[name] = time.perf_counter_ns() - start
            if index >= warmups:
                ratios.append(elapsed["ak"] / elapsed["c"])
                for name, value in elapsed.items():
                    samples_ns[name].append(value)

        bootstrap = random.Random(SEED)
        medians = sorted(
            statistics.median(bootstrap.choices(ratios, k=samples)) for _ in range(10_000)
        )
        target = subprocess.check_output([clang, "-dumpmachine"], text=True).strip()
        print(f"{version}, {target}, {optimization}, {samples} pairs, {warmups} warm-ups, seed {SEED}")
        print("Each run awaits 100,000 nine-frame tasks that yield once.")
        print("Each successful run allocates 900,000 child frames, at most 9 live at once.")
        for name, binary in binaries.items():
            digest = hashlib.sha256(binary.read_bytes()).hexdigest()
            print(f"{name}: {statistics.median(samples_ns[name]) / 1e6:.3f} ms, SHA-256 {digest}")
        print(f"Median Akrilogos/C ratio: {statistics.median(ratios):.3f}"
              f" (95% bootstrap CI {medians[250]:.3f}–{medians[9749]:.3f})")
        print("LLVM frame layouts:")
        for line in ir.read_text().splitlines():
            if ".frame = type" in line:
                print(line)
        print("Native stack usage per compiled function:")
        for report in sorted(directory.glob("*.su")):
            print(report.read_text().strip())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, default=ROOT / "target/debug/ak")
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--samples", type=int, default=120)
    parser.add_argument("--warmups", type=int, default=20)
    parser.add_argument("--profile", choices=["regular", "release"], default="release")
    args = parser.parse_args()
    if args.samples < 1 or args.warmups < 0:
        parser.error("--samples must be positive and --warmups must be nonnegative")
    run(args.compiler.resolve(), args.clang, args.samples, args.warmups, args.profile)
