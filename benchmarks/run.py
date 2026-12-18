"""Run from the repository root with a release build of ma. No third-party packages."""
import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
EXAMPLES = ROOT.parent / "examples/native"
STREAM_SUM = EXAMPLES / "stream-sum"
BYTE_SWAP = EXAMPLES / "byte-swap"


def run_once(command, expected, blocks=1):
    # wait4 reports the individual child's peak, separate from builds and earlier runs.
    with tempfile.TemporaryFile() as output:
        start = time.perf_counter_ns()
        with subprocess.Popen(command, stdout=output, stdin=subprocess.DEVNULL) as child:
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
            elapsed = time.perf_counter_ns() - start
            if child.returncode:
                raise subprocess.CalledProcessError(child.returncode, command)
        output.seek(0)
        for index in range(blocks):
            if output.read(len(expected)) != expected:
                raise ValueError(f"{command} incorrect output in block {index}")
        if output.read(1):
            raise ValueError(f"{command} extra output")
    rss = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    return elapsed / 1e6, rss


def byte_swap_allocations(opts, work, flags):
    # Count separately so the accounting code cannot affect the timed run.
    source, app = work / "byte-swap.c", work / "meter"
    subprocess.run([opts.ma, "compile", BYTE_SWAP, "--target", "c", *flags,
                    "-o", source], check=True)
    subprocess.run([os.getenv("CC", "cc"), "-std=c11", "-O2" if flags else "-O0",
                    "-fno-fast-math", "-ffp-contract=off", "-include", ROOT / "meter.h",
                    source, "-lm", "-o", app], check=True)
    result = subprocess.run([app, work / "input"], stdout=subprocess.DEVNULL,
                            stderr=subprocess.PIPE, check=True)
    calls, peak, live = map(int, result.stderr.split())
    if live:
        raise ValueError(f"byte-swap leaked {live} bytes")
    return dict(alloc_calls=calls, peak_allocated_bytes=peak)


def measure(opts, work, release):
    flags = ["--release"] if release else []

    def build(project, output, *extra):
        command = [opts.ma, "build", project, *flags, *extra, "-o", output]
        times = []
        for _ in range(opts.runs):
            start = time.perf_counter_ns()
            subprocess.run(command, check=True)
            times.append((time.perf_counter_ns() - start) / 1e6)
        return round(statistics.median(times), 3)

    def bench(case, command, expected, artifact, build_ms, blocks=1):
        run_once(command, expected, blocks)
        samples = [run_once(command, expected, blocks) for _ in range(opts.runs)]
        elapsed = statistics.median(t for t, _ in samples)
        metrics = {}
        if case == "byte-swap":
            metrics = byte_swap_allocations(opts, work, flags)
            metrics["throughput_mib_s"] = round(opts.mib * 1000 / elapsed, 3)
        print(json.dumps(dict(case=case, mode="release" if release else "default",
                              build_ms=build_ms, bytes=artifact.stat().st_size,
                              run_ms=round(elapsed, 3),
                              peak_rss_bytes=statistics.median(r for _, r in samples),
                              **metrics),
                         ensure_ascii=False), flush=True)

    app = work / "app"
    for case, project, args, expected in [
        ("stream-sum", STREAM_SUM, [work / "input"], f"{opts.mib * 131072}\n".encode()),
        ("integer", ROOT / "累加.码", [], b"9007199255740993\n"),
        ("bytes", ROOT / "字节.码", [], b"5000050000\n"),
        ("collections", ROOT / "分组.码", [], b"79\n80000\n"),
    ]:
        elapsed = build(project, app)
        bench(case, [app, *args], expected, app, elapsed)
    elapsed = build(BYTE_SWAP, app)
    bench("byte-swap", [app, work / "input"], (1).to_bytes(8, "big") * 131072,
          app, elapsed, blocks=opts.mib)
    archive = work / "stream-sum.a"
    elapsed = build(STREAM_SUM, archive, "--kind", "staticlib", "--no-alloc")
    subprocess.run([os.getenv("CC", "cc"), "-std=c11", "-O2", "-pthread", "-I", work,
                    ROOT / "calls.c", archive, "-lm", "-o", app], check=True)
    for workers in (1, 8):
        bench(f"c-{workers}", [app, str(workers)], b"254991808\n", archive, elapsed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ma", type=Path, default=ROOT.parent / "target/release/ma")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--mib", type=int, default=8)
    opts = parser.parse_args()
    if opts.runs < 1 or opts.mib < 1:
        parser.error("--runs and --mib must be positive")
    print(json.dumps(dict(runs=opts.runs, mib=opts.mib)), flush=True)
    with tempfile.TemporaryDirectory() as path:
        work = Path(path)
        block = (1).to_bytes(8, "little") * 131072
        with (work / "input").open("wb") as output:
            for _ in range(opts.mib):
                output.write(block)
        for release in (False, True):
            measure(opts, work, release)


if __name__ == "__main__":
    main()
