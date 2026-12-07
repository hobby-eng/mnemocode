#!/usr/bin/env python3
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

parser = argparse.ArgumentParser()
parser.add_argument("--label", required=True)
parser.add_argument("--cwd", required=True)
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
command = args.command
if command and command[0] == "--":
    command = command[1:]
if not command:
    raise SystemExit("missing command")
out = Path(os.environ["BIP_TOOLS_WORKSPACE"]) / "tmp/mnemocode-aud-016/evidence"
out.mkdir(parents=True, exist_ok=True)
log_path = out / f"{args.label}.log"
record_path = out / f"{args.label}.command.json"
started = datetime.datetime.now(datetime.timezone.utc)
monotonic = time.monotonic()
resources = []

def sample():
    mem = {}
    for line in Path("/proc/meminfo").read_text().splitlines():
        key, value = line.split(":", 1)
        if key in {"MemTotal", "MemAvailable", "SwapFree"}:
            mem[key] = int(value.strip().split()[0]) * 1024
    temperatures = {}
    for zone in Path("/sys/class/thermal").glob("thermal_zone*"):
        try:
            kind = (zone / "type").read_text().strip()
            if kind in {"acpitz", "TCPU", "TCPU_PCI", "x86_pkg_temp"}:
                temperatures[str(zone)] = {
                    "type": kind,
                    "milliCelsius": int((zone / "temp").read_text().strip()),
                }
        except (OSError, ValueError):
            pass
    resources.append({"monotonicSeconds": time.monotonic() - monotonic, "memory": mem, "thermal": temperatures})

sample()
with log_path.open("wb") as log:
    process = subprocess.Popen(command, cwd=args.cwd, stdout=log, stderr=subprocess.STDOUT)
    while process.poll() is None:
        time.sleep(5)
        sample()
    exit_code = process.returncode
ended = datetime.datetime.now(datetime.timezone.utc)
sample()
log_hash = hashlib.sha256(log_path.read_bytes()).hexdigest()
record = {
    "label": args.label,
    "command": command,
    "cwd": args.cwd,
    "startedUtc": started.isoformat().replace("+00:00", "Z"),
    "endedUtc": ended.isoformat().replace("+00:00", "Z"),
    "durationSeconds": time.monotonic() - monotonic,
    "exitCode": exit_code,
    "logSha256": log_hash,
    "resources": resources,
}
record_path.write_text(json.dumps(record, indent=2) + "\n")
print(json.dumps({k: record[k] for k in ("label", "exitCode", "startedUtc", "endedUtc", "durationSeconds", "logSha256")}))
raise SystemExit(exit_code)
