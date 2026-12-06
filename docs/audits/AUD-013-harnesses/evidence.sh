#!/usr/bin/env bash
# evidence.sh NAME [ENV=VALUE ...] -- COMMAND...: runs COMMAND from the repository root and keeps
# NAME.log and NAME.command.json (command, environment, UTC start and end, exit code, log SHA-256)
# in docs/audits/$AUDIT-evidence (AUDIT is AUD-013 unless set), which git ignores. The exit code
# is COMMAND's.
set -euo pipefail
cd -- "${0%/*}"
root="$(git rev-parse --show-toplevel)"
out="$root/docs/audits/${AUDIT:-AUD-013}-evidence"
mkdir -p "$out"
name="$1"
shift
envs=()
while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
  envs+=("$1")
  shift
done
shift
# Sets JSON to "$1" as a JSON string: backslashes and quotes escaped.
json() {
  local text="${1//\\/\\\\}"
  text="${text//\"/\\\"}"
  JSON="\"$text\""
}
log="$out/$name.log"
start="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
code=0
(cd "$root" && env "${envs[@]}" "$@") > "$log" 2>&1 || code="$?"
end="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
read -r sum _ < <(sha256sum "$log")
json "$*"
command_json="$JSON"
json "${envs[*]-}"
environment_json="$JSON"
{
  printf '{\n  "command": %s,\n' "$command_json"
  printf '  "environment": %s,\n' "$environment_json"
  printf '  "cwd": "repository root",\n  "startedUtc": "%s",\n  "endedUtc": "%s",\n' "$start" "$end"
  printf '  "exitCode": %s,\n  "logSha256": "%s"\n}\n' "$code" "$sum"
} > "$out/$name.command.json"
echo "$name exit=$code"
exit "$code"
