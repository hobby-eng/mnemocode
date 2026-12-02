#!/usr/bin/env bash
# evidence.sh NAME [ENV=VALUE ...] -- COMMAND...: runs COMMAND from the repository root and keeps
# NAME.log and NAME.command.json (command, environment, UTC start and end, exit code, log SHA-256)
# in docs/audits/AUD-011-evidence.
set -euo pipefail
cd -- "${0%/*}"
root="$(git rev-parse --show-toplevel)"
out="$root/docs/audits/AUD-011-evidence"
mkdir -p "$out"
name="$1"
shift
envs=()
while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
  envs+=("$1")
  shift
done
shift
log="$out/$name.log"
start="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
code=0
(cd "$root" && env "${envs[@]}" "$@") > "$log" 2>&1 || code="$?"
end="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
sum="$(sha256sum < $log | cut -d' ' -f1)"
{
  printf '{\n  "command": "%s",\n' "$*"
  printf '  "environment": "%s",\n' "${envs[*]-}"
  printf '  "cwd": "repository root",\n  "startedUtc": "%s",\n  "endedUtc": "%s",\n' "$start" "$end"
  printf '  "exitCode": %s,\n  "logSha256": "%s"\n}\n' "$code" "$sum"
} > "$out/$name.command.json"
echo "$name exit=$code"
exit "$code"
