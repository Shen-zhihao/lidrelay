#!/usr/bin/env bash
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
package="$repo/native/macos"

swift test --package-path "$package" --enable-code-coverage
report="$(swift test --package-path "$package" --show-codecov-path)"
if [[ ! -s "$report" ]]; then
    printf 'Swift coverage report was not generated: %s\n' "$report" >&2
    exit 1
fi
printf 'Swift coverage report: %s\n' "$report"

python3 - "$package" "$report" <<'PY'
import json
from pathlib import Path
import sys

source_root = Path(sys.argv[1]) / "Sources" / "RelayNestNative"
required = (
    "App/BatteryMonitor.swift",
    "App/LidSleepController.swift",
    "App/LidSleepState.swift",
    "Helper/PMSetSleepControl.swift",
    "Helper/SleepHelperCore.swift",
)

with open(sys.argv[2], encoding="utf-8") as report:
    summaries = {
        Path(entry["filename"]).resolve(): entry["summary"]["lines"]
        for result in json.load(report)["data"]
        for entry in result["files"]
    }

failures = []
for name in required:
    lines = summaries.get((source_root / name).resolve())
    if lines is None or lines["count"] == 0:
        failures.append(f"{name}: no executable lines reported")
    elif lines["covered"] != lines["count"]:
        failures.append(f"{name}: {lines['covered']}/{lines['count']} lines covered")

if failures:
    sys.exit("Swift native coverage gate failed:\n" + "\n".join(failures))

print(f"{len(required)} Swift logic files reached 100% line coverage.")
PY
