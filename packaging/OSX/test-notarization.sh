#!/usr/bin/env bash
# Exercise the receipt and Apple response checks without a Mac or signing credentials.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$ROOT/packaging/OSX/notarization.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/notecraft-notary.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
cd "$work"

id=01234567-89ab-cdef-0123-456789abcdef
other=abcdef01-2345-6789-abcd-ef0123456789
dmg=NoteCraft-1.2.3-macos-x86_64.dmg
zip=NoteCraft-cli-1.2.3-macos-x86_64.zip
printf 'signed image\n' > "$dmg"
printf 'signed CLI\n' > "$zip"
printf '{"id":"%s","message":"Successfully uploaded file"}\n' "$id" |
  save_submission "$dmg" "$zip" > submission.json
[[ "$(read_submission "$dmg" "$zip" submission.json)" == "$id" ]]

reject() {
  if "$@" > output 2>&1; then
    echo "unexpected success: $*" >&2
    exit 1
  fi
}
reject save_submission "$dmg" "$zip" <<< '{"id":"not-a-uuid"}'
reject save_submission "$dmg" "$zip" <<< '{}'
reject save_submission "$dmg" "$zip" <<< "{\"id\":\"$id\\n\"}"
reject save_submission "$dmg" "$zip" <<< "{\"id\":\"$id\"} {}"
reject read_submission "$dmg" "$zip" submission.json unexpected
reject read_submission "$zip" "$dmg" submission.json
cp "$dmg" original
printf 'changed\n' >> "$dmg"
reject read_submission "$dmg" "$zip" submission.json
mv original "$dmg"
printf 'changed\n' >> "$zip"
reject read_submission "$dmg" "$zip" submission.json
reject read_submission "$dmg" "$zip" missing.json

# Only the exact submission's Accepted response may allow stapling.
check_result() {
  local expected=$1 actual=0
  printf '{"id":"%s","status":"%s"}\n' "$2" "$3" | check_notarization "$id" || actual=$?
  [[ "$actual" == "$expected" ]] || {
    echo "expected $expected for $3, got $actual" >&2
    exit 1
  }
}
check_result 0 "$id" Accepted
check_result 75 "$id" 'In Progress'
check_result 65 "$id" Invalid
check_result 65 "$id" Rejected
check_result 1 "$other" Accepted
check_result 1 "$id" Unknown
reject check_notarization "$id" <<< '{}'
reject check_notarization "$id" <<< 'not JSON'

check_query_failure() {
  local expected=$1 response=$2 actual=0
  check_notarization "$id" 1 <<< "$response" || actual=$?
  [[ "$actual" == "$expected" ]] || {
    echo "expected query failure $expected, got $actual for $response" >&2
    exit 1
  }
}
check_query_failure 75 'Error Domain=NSURLErrorDomain Code=-1001 "The request timed out."'
check_query_failure 75 'Error Domain=NSURLErrorDomain Code=-1009 "The Internet connection appears to be offline."'
check_query_failure 1 'Error: HTTP status code: 401. Invalid credentials.'
check_query_failure 1 "{\"id\":\"$id\",\"status\":\"Accepted\"}"
echo 'macOS notarization receipt and response checks passed'
