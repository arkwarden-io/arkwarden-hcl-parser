#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Checks that scripts/differential.sh sets aside the number limit (tests/limits) and
# nothing more.
#
# Needs cargo, go and jq.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/alone" "$work/mixed"
cp tests/limits/number-out-of-range.tf "$work/alone/"
cp tests/limits/number-and-legacy-index.tf "$work/mixed/"

if ! out=$(scripts/differential.sh "$work/alone" 2>&1) || [[ $out != *"1 set aside for known limits"* ]]; then
  echo "a number out of range was not set aside:" >&2
  echo "$out" >&2
  exit 1
fi
if out=$(scripts/differential.sh "$work/mixed" 2>&1) || [[ $out != *"parsers disagree on 1 of 1 files"* ]]; then
  echo "a second disagreement in a file with a number out of range was not reported:" >&2
  echo "$out" >&2
  exit 1
fi
echo "differential.sh sets aside the number limit and nothing more"
