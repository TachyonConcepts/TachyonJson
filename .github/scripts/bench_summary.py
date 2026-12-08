"""Turns criterion's results in target/criterion into Markdown tables.

Usage: bench_summary.py "<machine description>"
"""

import json
import sys
from pathlib import Path

GROUPS = [
    "TechEmpower /json",
    "TechEmpower /queries, 20 rows",
    "API object",
    "1 KiB string, nothing to escape",
    "1 KiB string, quotes and newlines",
    "256 integers",
    "256 floats",
]


def results():
    for bench in Path("target/criterion").glob("**/new/benchmark.json"):
        info = json.loads(bench.read_text())
        estimates = json.loads((bench.parent / "estimates.json").read_text())
        yield info["group_id"], info["function_id"], estimates["median"]["point_estimate"]


def main():
    machine = sys.argv[1] if len(sys.argv) > 1 else "this machine"
    by_group = {}
    for group, name, ns in results():
        by_group.setdefault(group, []).append((ns, name))

    print(f"## Benchmarks on {machine}\n")
    print("Median nanoseconds per call, fastest first. If tachyon_json is not")
    print("on top somewhere, that is the proof otherwise. Please open an issue.\n")
    for group in GROUPS:
        rows = sorted(by_group.get(group, []))
        if not rows:
            continue
        # The floor for scale is not a contender; it goes last.
        scale = [r for r in rows if "for scale" in r[1]]
        rows = [r for r in rows if "for scale" not in r[1]] + scale
        fastest = rows[0][0]
        print(f"### {group}\n")
        print("| | ns | vs fastest |")
        print("|---|---:|---:|")
        for ns, name in rows:
            ratio = f"{ns / fastest:.2f}x"
            if name.startswith("tachyon_json") and "1.0" not in name:
                print(f"| **{name}** | **{ns:.1f}** | {ratio} |")
            else:
                print(f"| {name} | {ns:.1f} | {ratio} |")
        print()


main()
