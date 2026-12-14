#!/usr/bin/env bash
# Sourced by package.sh and the macOS packaging workflow with set -euo pipefail.
# Bind Apple's ID to the exact pre-stapling files retained by Actions.
NOTARY_UUID='^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\z'

save_submission() {
  [[ $# == 2 ]] || return 1
  local hashes
  hashes="$(shasum -a 256 "$1" "$2")" || return 1
  jq -es --arg uuid "$NOTARY_UUID" --arg hashes "$hashes" '
    select(length == 1) | .[0].id |
    select(test($uuid; "i")) |
    {id: ., hashes: $hashes}'
}

read_submission() {
  [[ $# == 3 ]] || return 1
  local hashes
  hashes="$(shasum -a 256 "$1" "$2")" || return 1
  jq -ers --arg uuid "$NOTARY_UUID" --arg hashes "$hashes" '
    select(length == 1) | .[0] | select(.hashes == $hashes) | .id |
    select(test($uuid; "i"))' "$3"
}

# Read the status response or classify a failed status query.
check_notarization() {
  local status query_exit="${2:-0}"
  if (( query_exit != 0 )); then
    local error transport='NSURLErrorDomain Code=-(1001|1005|1009)([[:space:]]|$)'
    error="$(cat)" || return 1
    if [[ "$error" =~ $transport ]]; then
      return 75
    fi
    return 1
  fi
  status="$(jq -ers --arg id "$1" 'select(length == 1) | .[0] | select(.id == $id) | .status')" || return 1
  case "$status" in
    Accepted) return 0 ;;
    'In Progress') return 75 ;;
    Invalid|Rejected) return 65 ;;
    *) return 1 ;;
  esac
}

apple_notary() {
  xcrun notarytool "$@" --apple-id "${APPLE_ID:?missing Apple ID}" \
    --team-id "${APPLE_TEAM_ID:?missing Apple team}" --password "${APPLE_APP_PASSWORD:?missing app password}"
}

finish_notarization() {
  local dmg="$1" id="$2" result query_exit code remaining
  local deadline=$((SECONDS + 180 * 60))
  echo "Waiting for Apple submission $id"
  while :; do
    query_exit=0
    result="$(apple_notary info "$id" --output-format json 2>&1)" || query_exit=$?
    if (( query_exit != 0 )); then
      printf '%s\n' "$result" >&2
    fi
    code=0
    check_notarization "$id" "$query_exit" <<< "$result" || code=$?
    case "$code" in
      0) break ;;
      75)
        remaining=$((deadline - SECONDS))
        if (( remaining <= 0 )); then
          echo "Apple submission $id is still unconfirmed. Re-run the failed job to resume." >&2
          return 75
        fi
        sleep "$((remaining < 60 ? remaining : 60))"
        ;;
      65)
        echo "Apple rejected submission $id. Fetching the notary log." >&2
        apple_notary log "$id" >&2 || true
        return 65
        ;;
      *)
        echo "Cannot confirm Apple's response for submission $id." >&2
        return 1
        ;;
    esac
  done
  xcrun stapler staple "$dmg" || return 1
  xcrun stapler validate "$dmg"
}
