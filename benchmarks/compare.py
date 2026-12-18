"""Compare standalone CLI programs. Requires Python 3.9+, clang, rustc, Node and ma."""
import argparse
import hashlib
import json
import math
import random
import re
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

from run import ROOT, STREAM_SUM, run_once

TOOLS = ("ma", "clang", "rustc", "node", "python")
VERSION = re.compile(r"[0-9]+\.[0-9]+(?:\.[0-9]+)?")

LANGUAGES = {
    "ma": "码（原生）",
    "c": "C",
    "rust": "Rust",
    "js": "JavaScript",
    "ma-js": "码（JS）",
    "python": "Python",
}
CASES = {
    "hello": "启动并打印",
    "primes": "100 万以内的质数",
    "sort-lines": "10 万行文本排序",
    "stream-sum": "8 MiB 二进制求和",
}
ENGLISH_LABELS = {
    "ma": "Ma (native)",
    "ma-js": "Ma (JS)",
    "hello": "Start and print",
    "primes": "Count and sum primes up to 1,000,000",
    "sort-lines": "Sort 100,000 lines",
    "stream-sum": "Sum 8 MiB of binary data",
}


def inputs(work):
    yield "hello", [], "你好，世界！\n".encode()

    # Independent oracle: the six timed implementations all use trial division.
    limit = 1_000_000
    sieve = bytearray(b"\x01") * (limit + 1)
    sieve[:2] = b"\x00\x00"
    for d in range(2, math.isqrt(limit) + 1):
        if sieve[d]:
            sieve[d * d::d] = bytes((limit - d * d) // d + 1)
    total = sum(i for i, prime in enumerate(sieve) if prime)
    yield "primes", [str(limit)], f"{sum(sieve)}\n{total}\n".encode()

    rng = random.Random(42)
    ids = [rng.getrandbits(16) for _ in range(100_000)]
    lines = work / "lines.txt"
    lines.write_bytes(b"\n".join(b"item-%05d" % i for i in ids))
    expected = b"".join(b"item-%05d\n" % i for i in sorted(ids))
    yield "sort-lines", [lines], expected

    # Each partial and final sum fits u64. The final sum needs more than 53 bits.
    rng = random.Random(42)
    binary = work / "values.bin"
    total = 0
    with binary.open("wb") as out:
        for _ in range(1 << 20):
            value = rng.getrandbits(40)
            total += value
            out.write(value.to_bytes(8, "little"))
    yield "stream-sum", [binary], f"{total}\n".encode()


def commands(case, work, ma, node):
    sources = ROOT / "cases" / case
    source = {
        "hello": ROOT.parent / "examples/你好.码",
        "stream-sum": STREAM_SUM,
    }.get(case, sources / "主.码")
    exe = work / case
    exe.mkdir()
    subprocess.run([ma, "build", source, "--release", "--cc", "clang",
                    "-o", exe / "ma"], check=True)
    subprocess.run([ma, "compile", source, "-o", exe / "ma.mjs"], check=True)
    subprocess.run(["clang", "-std=c11", "-O2", sources / "main.c",
                    "-o", exe / "c"], check=True)
    subprocess.run(["rustc", "--edition=2021", "-O", sources / "main.rs",
                    "-o", exe / "rust"], check=True)
    return {
        "ma": [exe / "ma"],
        "c": [exe / "c"],
        "rust": [exe / "rust"],
        "js": [node, sources / "main.mjs"],
        "ma-js": [node, exe / "ma.mjs"],
        "python": [sys.executable, sources / "main.py"],
    }


def compare(opts, work, node):
    results = {}
    for case, args, expected in inputs(work):
        programs = commands(case, work, opts.ma, node)
        samples = {name: [] for name in LANGUAGES}
        result = {"stdout_sha256": hashlib.sha256(expected).hexdigest()}
        if args and isinstance(args[0], Path):
            result["input_sha256"] = hashlib.sha256(args[0].read_bytes()).hexdigest()
        results[case] = result

        def run(name):
            try:
                return run_once([*programs[name], *args], expected)
            except (ValueError, subprocess.CalledProcessError) as error:
                raise SystemExit(f"{case}/{name}: {error}") from error

        for name in LANGUAGES:
            run(name)  # Check all programs before timing, warming the filesystem cache.
        if opts.check:
            print(f"{case}: {len(programs)} implementations OK")
            continue

        order = list(LANGUAGES)
        for _ in range(opts.runs):
            for name in order:
                samples[name].append(run(name))
            order = order[1:] + order[:1]

        for name, data in samples.items():
            times, rss = zip(*data)
            result[name] = {
                "median_ms": round(statistics.median(times), 6),
                "samples_ms": [round(value, 6) for value in times],
                "median_peak_rss_bytes": statistics.median(rss),
            }
    return results


def table(results, *, memory=False, english=False):
    unit = "MiB" if memory else "毫秒"
    title = f"任务（{unit}）"
    if english:
        title = "Task (MiB)" if memory else "Task (ms)"
    labels = ENGLISH_LABELS if english else {}
    columns = [labels.get(key, name) for key, name in LANGUAGES.items()]
    rows = [
        f"| {title} | " + " | ".join(columns) + " |",
        "|---|" + "---:|" * len(LANGUAGES),
    ]
    for case, label in CASES.items():
        row = []
        for name in LANGUAGES:
            data = results[case][name]
            value = data["median_peak_rss_bytes"] / (1024 ** 2) if memory else data["median_ms"]
            row.append(f"{value:.2f}")
        rows.append(f"| {labels.get(case, label)} | " + " | ".join(row) + " |")
    return "\n".join(rows)


def check_reference(digests):
    # Check the published data, never compare a CI runner's speed to this machine.
    report = json.loads((ROOT / "reference.json").read_text(encoding="utf-8"))
    if set(report) != {*TOOLS, "runs", "warmups", "cases"} or any(
        not VERSION.fullmatch(report[name]) for name in TOOLS
    ):
        raise SystemExit("reference.json must contain only tool version numbers and benchmark data")
    if report["cases"].keys() != digests.keys() or digests.keys() != CASES.keys():
        raise SystemExit("benchmark cases do not match reference.json")
    for case, record in report["cases"].items():
        if any(record.get(k) != v for k, v in digests[case].items()):
            raise SystemExit(f"{case}: input or expected output differs from reference.json")
        for name in LANGUAGES:
            data = record[name]
            samples = data["samples_ms"]
            if len(samples) != report["runs"] or not math.isclose(
                statistics.median(samples), data["median_ms"], abs_tol=0.000001
            ):
                raise SystemExit(f"{case}/{name}: invalid reference samples or median")
    results = report["cases"]
    for readme, expected in [
        (ROOT.parent / "README.md", table(results)),
        (ROOT.parent / "README.en.md", table(results, english=True)),
        (ROOT / "README.md", table(results, memory=True)),
    ]:
        if expected not in readme.read_text(encoding="utf-8"):
            raise SystemExit(f"{readme} does not match reference.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ma", type=Path, default=ROOT.parent / "target/release/ma")
    parser.add_argument("--runs", type=int, default=12, help="timed rounds, default 12")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="check outputs once and verify README data")
    mode.add_argument("--json", type=Path, help="also write versions and samples to a file")
    opts = parser.parse_args()
    if opts.runs < 1:
        parser.error("--runs must be positive")
    if not opts.ma.is_file():
        parser.error("build ma first with cargo build --release --locked or pass --ma PATH")
    opts.ma = opts.ma.resolve()

    # Avoid measuring the startup cost of a Node version manager's shim.
    node = subprocess.check_output(["node", "-p", "process.execPath"], text=True).strip()
    with tempfile.TemporaryDirectory() as temp:
        results = compare(opts, Path(temp), node)
    if opts.check:
        check_reference(results)
        return

    def version(command):
        # Tool banners can include build hosts, local paths and revision IDs.
        banner = subprocess.check_output([command, "--version"], text=True).splitlines()[0]
        match = VERSION.search(banner)
        if not match:
            raise SystemExit("cannot identify a benchmark tool version")
        return match.group()

    report = {
        "ma": version(opts.ma), "clang": version("clang"), "rustc": version("rustc"),
        "node": version(node), "python": version(sys.executable),
        "runs": opts.runs, "warmups": 1, "cases": results,
    }
    if opts.json:
        opts.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(table(results))
    print()
    print(table(results, memory=True))


if __name__ == "__main__":
    main()
