#!/usr/bin/env bash
# Fails when a binary needs a newer glibc than the oldest one the Linux packages support.
# usage: glibc-check.sh <max version, e.g. 2.35> <binary>...
# A binary built on a newer distribution than that refuses to start on the older one with
# "GLIBC_2.xx not found" (issue #913), so the packaging job stops here instead.
set -euo pipefail
[[ $# -ge 2 ]] || { echo "usage: $0 <max glibc version> <binary>..." >&2; exit 2; }
max=$1
shift
status=0
for binary in "$@"; do
  needed=$(objdump -T "$binary" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)
  if [[ -z "$needed" ]]; then
    echo "$binary: no versioned glibc symbols"
  elif [[ $(printf '%s\n%s\n' "$needed" "$max" | sort -V | tail -n 1) != "$max" ]]; then
    echo "::error::$binary needs glibc $needed, newer than the supported $max"
    status=1
  else
    echo "$binary: needs glibc $needed (supported: $max and later)"
  fi
done
exit $status
