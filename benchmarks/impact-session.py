#!/usr/bin/env python3
"""Measure fresh and subsequent component-impact responses on Linux."""

import argparse
import json
import os
import statistics
import subprocess
import tempfile
import time


def measure(command, selectors, options):
    with tempfile.TemporaryFile(mode="w+") as warnings:
        start = time.perf_counter()
        child = subprocess.Popen(
            [*command, "session", *options],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=warnings,
            text=True,
        )
        times, pages = [], []
        assert child.stdin is not None and child.stdout is not None
        try:
            for selector in selectors:
                child.stdin.write(selector + "\n")
                child.stdin.flush()
                line = child.stdout.readline()
                if not line:
                    warnings.seek(0)
                    raise RuntimeError(f"No response for {selector}: {warnings.read()}")
                times.append(time.perf_counter() - start)
                pages.append(json.loads(line))
                start = time.perf_counter()
        finally:
            child.stdin.close()
            child.stdout.close()
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        warnings.seek(0)
        diagnostics = warnings.read()
        if child.returncode != 0:
            raise RuntimeError(f"Session exited with {child.returncode}: {diagnostics}")
        return times, usage.ru_maxrss / 1024, pages, diagnostics


def describe(label, samples, factor=1):
    median, low, high = map(
        lambda value: value * factor, (statistics.median(samples), min(samples), max(samples))
    )
    print(f"{label}: {median:.3f} [{low:.3f}..{high:.3f}]")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, help="Prebuilt benchmark-profile Query executable")
    parser.add_argument("--root", required=True, help="Pinned checkout to analyze")
    parser.add_argument("--package", help="Limit target package")
    parser.add_argument("--runs", type=int, default=3, help="Measured sessions after one warm-up")
    parser.add_argument("selectors", nargs="+", help="Selectors to query in order in each session")
    args = parser.parse_args()
    if args.runs < 1 or len(args.selectors) < 2:
        parser.error("Provide at least one measured run and two selectors")
    if any(not selector or "\n" in selector or "\r" in selector for selector in args.selectors):
        parser.error("Each selector must occupy one nonempty line")

    command = [args.binary, "--root", args.root, "component", "impact"]
    options = ["--page", "1", "--per-page", "25"]
    if args.package:
        options.extend(["--package", args.package])
    expected = subprocess.run(
        [*command, "list-many", *args.selectors, *options],
        capture_output=True,
        text=True,
        check=True,
    )
    expected_pages = json.loads(expected.stdout)
    cold, warm, rss = [], [], []
    for i in range(args.runs + 1):
        (first, *rest), peak, pages, warnings = measure(command, args.selectors, options)
        if pages != expected_pages or warnings != expected.stderr:
            raise RuntimeError("The live session did not match a fresh batch")
        if i:
            cold.append(first)
            warm.extend(rest)
            rss.append(peak)
    print("Matching affected-component totals:", [page["totalRows"] for page in expected_pages])
    describe("First response (s)", cold)
    describe("Subsequent responses (ms)", warm, factor=1000)
    describe("Session peak RSS (MiB)", rss)


if __name__ == "__main__":
    main()
