"""Read a CSV from observe_overlay.ps1 without starting or controlling the app."""

import argparse
import csv
import math
from pathlib import Path
from statistics import median

FIELDS = ("elapsed_s", "working_set_mib", "private_commit_mib", "handles", "cpu_one_core_pct")
WINDOW = 5 * 60
TARGET = 4 * 60 * 60
MAX_INTERVAL = 300  # Largest interval supported by observe_overlay.ps1.


def read_samples(stream):
    rows = csv.reader(stream, strict=True)
    if tuple(next(rows, ())) != FIELDS:
        raise ValueError("Expected the CSV header from observe_overlay.ps1")
    samples = []
    for row in rows:
        if len(row) != len(FIELDS):
            raise ValueError(f"Missing or extra field on line {rows.line_num}")
        point = {}
        for key, raw in zip(FIELDS, row):
            # The first CPU sample has no preceding interval.
            if key == "cpu_one_core_pct" and not samples and not raw:
                continue
            try:
                value = float(raw.replace(",", "."))
            except ValueError:
                raise ValueError(f"Invalid {key} on line {rows.line_num}") from None
            if not math.isfinite(value) or value < 0 or (key == "handles" and not value.is_integer()):
                raise ValueError(f"Invalid {key} on line {rows.line_num}")
            point[key] = value
        if samples and point["elapsed_s"] <= samples[-1]["elapsed_s"]:
            raise ValueError(f"Non-increasing elapsed time on line {rows.line_num}")
        samples.append(point)
    if len(samples) < 2:
        raise ValueError("At least two samples are required")
    return samples


def summarize(samples):
    start = samples[0]["elapsed_s"]
    end = samples[-1]["elapsed_s"]
    gaps = [b["elapsed_s"] - a["elapsed_s"] for a, b in zip(samples, samples[1:])]
    lines = [
        f"Samples: {len(samples)} | elapsed: {start:.2f} to {end:.2f} s",
        f"Sampling interval: median {median(gaps):.2f} s | max {max(gaps):.2f} s",
    ]
    interval = median(gaps)
    if end < TARGET or start >= min(interval, MAX_INTERVAL):
        lines.append("Partial log: missing the start or the 4-hour mark.")
    # Two widely separated samples can have a deceptively regular interval.
    limit = 1.5 * min(interval, MAX_INTERVAL)
    breaks = [(a["elapsed_s"], b["elapsed_s"]) for a, b in zip(samples, samples[1:])
              if b["elapsed_s"] - a["elapsed_s"] > limit]
    if breaks:
        lines.append("Uneven sampling: check for sleep or missed observations.")
        left, right = max(breaks, key=lambda bounds: bounds[1] - bounds[0])
        lines.append(f"Gaps: {len(breaks)} | longest: {left:g} to {right:g} s")
    for key in FIELDS[1:]:
        values = [p[key] for p in samples if key in p]
        lines.append(f"{key}: median {median(values):g} | peak {max(values):g}")
    if end - start < 2 * WINDOW:
        return "\n".join(lines + ["Log too short for two 5-minute windows."])

    first = [p for p in samples if p["elapsed_s"] < start + WINDOW]
    last = [p for p in samples if p["elapsed_s"] > end - WINDOW]
    if min(len(first), len(last)) < 2:
        return "\n".join(lines + ["Too few samples in the first or last 5 minutes."])
    lines.append(f"First vs last 5 minutes: medians ({len(first)} / {len(last)} rows)")
    for key in FIELDS[1:]:
        before = median(p[key] for p in first if key in p)
        after = median(p[key] for p in last if key in p)
        lines.append(f"{key}: {before:g} -> {after:g} | delta {after - before:+.3f}")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path, help="One completed or partial observation log")
    args = parser.parse_args()
    try:
        with args.csv.open(encoding="utf-8-sig", newline="") as stream:
            print(summarize(read_samples(stream)))
    except (OSError, csv.Error, ValueError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
