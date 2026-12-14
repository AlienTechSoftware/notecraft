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

# A transient Apple lookup failure must not fail the job; the lookup is retried.
# Command substitution runs in a subshell, so the attempt count lives in a file.
sleep() { :; }
xcrun() { :; }
attempts_file="$work/attempts"
set_attempts() { printf '%s\n' "$1" > "$attempts_file"; }
bump_attempts() { local n; n=$(( $(cat "$attempts_file") + 1 )); set_attempts "$n"; echo "$n"; }
apple_notary() {
  case "$1" in
    wait) return 1 ;;
    info)
      local n; n=$(bump_attempts)
      if (( n <= 2 )); then return 1; fi
      printf '{"id":"%s","status":"Accepted"}\n' "$id"
      ;;
    *) return 1 ;;
  esac
}
printf 'stapled\n' > "$dmg"
set_attempts 0
finish_notarization "$dmg" "$id" > output 2>&1 ||
  { echo "transient lookup failure ended the job" >&2; cat output >&2; exit 1; }
[[ "$(cat "$attempts_file")" == 3 ]] || { echo "expected 3 lookups" >&2; exit 1; }

# A lookup that never recovers must still fail, after the bounded attempts.
apple_notary() {
  case "$1" in
    wait) return 1 ;;
    info) bump_attempts > /dev/null; return 1 ;;
    *) return 1 ;;
  esac
}
set_attempts 0
if finish_notarization "$dmg" "$id" > output 2>&1; then
  echo "persistent lookup failure reported success" >&2
  exit 1
fi
[[ "$(cat "$attempts_file")" == "${NOTARY_ATTEMPTS:-6}" ]] || {
  echo "expected ${NOTARY_ATTEMPTS:-6} lookups, got $(cat "$attempts_file")" >&2
  exit 1
}
# Stapling and validation fetch the ticket from Apple's CloudKit, which can drop the
# connection right after notarization (error 68). Retry the pair, then give up.
stapler_failures="$work/stapler-failures"
stapler_calls="$work/stapler-calls"
set_stapler_failures() { printf '%s\n' "$1" > "$stapler_failures"; printf '0\n' > "$stapler_calls"; }
xcrun() {
  if [[ "$1" == stapler ]]; then
    printf '%s\n' "$(( $(cat "$stapler_calls") + 1 ))" > "$stapler_calls"
    local left; left=$(cat "$stapler_failures")
    if (( left > 0 )); then printf '%s\n' "$((left - 1))" > "$stapler_failures"; return 1; fi
  fi
  return 0
}
apple_notary() { printf '{"id":"%s","status":"Accepted"}\n' "$id"; }
set_stapler_failures 0
set_attempts 0
finish_notarization "$dmg" "$id" > output 2>&1 ||
  { echo "accepted submission failed to staple" >&2; cat output >&2; exit 1; }
set_stapler_failures 2
finish_notarization "$dmg" "$id" > output 2>&1 ||
  { echo "transient staple failure ended the job" >&2; cat output >&2; exit 1; }
[[ "$(cat "$stapler_calls")" == 4 ]] || { echo "expected 2 failed staples and 1 good pair (4 calls), got $(cat "$stapler_calls")" >&2; exit 1; }
set_stapler_failures 99
if finish_notarization "$dmg" "$id" > output 2>&1; then
  echo "persistent staple failure reported success" >&2
  exit 1
fi
[[ "$(cat "$stapler_calls")" == 5 ]] || { echo "expected 5 staple attempts, got $(cat "$stapler_calls")" >&2; exit 1; }

echo 'macOS notarization receipt and response checks passed'
