#!/usr/bin/env bash
# Fetches into the folder $3 the Ubuntu packages that the list $2 names by SHA-256 and archive path.
# Each comes from the archive snapshot $1 or, where the snapshot fails, from Launchpad, which keeps
# every file Ubuntu published; either serves where the other fails, and a file is kept only with its
# listed SHA-256, so both give the same bytes.
set -euo pipefail
snapshot="$1"
list="$2"
folder="$3"
mkdir -p "$folder"

fetch() {
  curl --fail --silent --show-error --location --retry 3 --retry-delay 2 --max-time 300 \
    --output "$2" "$1"
}

while read -r sha path; do
  case "$sha" in '#'* | '') continue ;; esac
  name="${path##*/}"
  quoted="${name//+/%2B}"
  quoted="${quoted//\~/%7E}"
  file="$folder/$name"
  found=
  for round in 1 2 3 4 5; do
    for url in "https://snapshot.ubuntu.com/ubuntu/$snapshot/${path%/*}/$quoted" \
      "https://launchpad.net/ubuntu/+archive/primary/+files/$quoted"; do
      if fetch "$url" "$file" && echo "$sha  $file" | sha256sum --check --status; then
        found=yes
        break 2
      fi
      rm -f "$file"
    done
    sleep "$((round * 10))"
  done
  if [ -z "$found" ]; then
    echo "Neither the snapshot nor Launchpad gave $name with its SHA-256." >&2
    exit 1
  fi
done < "$list"
