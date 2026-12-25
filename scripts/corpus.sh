#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Fetches the repositories of the differential corpus into DEST/<name>, at the
# commits pinned in scripts/corpus.txt, and checks that their .tf files are the
# pinned ones. With --main it takes the head of each main branch instead, checks
# nothing and prints the lines to put in corpus.txt to move the pins there.
#
#   scripts/corpus.sh DEST [--main]
set -euo pipefail
list=$(cd "$(dirname "$0")" && pwd)/corpus.txt
dest=$1
head=${2:-}
[ -z "$head" ] || [ "$head" = --main ] || { echo "usage: scripts/corpus.sh DEST [--main]" >&2; exit 2; }

# One checksum over the path and content of every .tf file.
checksum() {
  (cd "$1" && find . -name '*.tf' -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) |
    sha256sum | cut -d' ' -f1
}

while read -r name commit sum; do
  case $name in '' | '#'*) continue ;; esac
  dir=$dest/$name
  # These repositories name their commits with SHA-256.
  git init --quiet --object-format=sha256 "$dir"
  git -C "$dir" fetch --quiet --depth 1 "https://github.com/arkwarden-io/arkwarden-$name" \
    "$([ -n "$head" ] && echo main || echo "$commit")"
  git -C "$dir" -c core.autocrlf=false checkout --quiet --detach FETCH_HEAD
  got=$(checksum "$dir")
  if [ -n "$head" ]; then
    echo "$name $(git -C "$dir" rev-parse HEAD) $got"
  elif [ "$got" != "$sum" ]; then
    echo "$name: the .tf files have checksum $got, not the pinned $sum" >&2
    exit 1
  fi
done < "$list"
