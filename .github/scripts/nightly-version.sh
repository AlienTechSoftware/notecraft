#!/usr/bin/env bash
# Read published tags from stdin. Print last published version, next version and whether main needs a bump.
set -euo pipefail

workspace_version=$1
numeric_version='(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'
last=$(sed -nE "s/^v($numeric_version)$/\1/p" | sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1)
base=${last:-${workspace_version%%-*}}
if [[ ! $base =~ ^$numeric_version$ ]]; then
  printf 'Cannot choose a nightly version from workspace version %s\n' "$workspace_version" >&2
  exit 1
fi

IFS=. read -r major minor patch <<<"$base"
version="$major.$minor.$((patch + 1))"
needs_bump=true
if [[ "$workspace_version" == "$version" ]]; then
  needs_bump=false
fi
printf '%s %s %s\n' "${last:-none}" "$version" "$needs_bump"
