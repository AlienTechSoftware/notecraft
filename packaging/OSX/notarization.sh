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

# Distinguish a pending submission (temporary failure) from Apple's rejection.
check_notarization() {
  local status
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

# Retry a read-only Apple lookup across transient network outages. Never retry a
# submission here: a second submit would create a second notarization.
NOTARY_ATTEMPTS="${NOTARY_ATTEMPTS:-6}"
NOTARY_RETRY_DELAY="${NOTARY_RETRY_DELAY:-60}"
retry_notary_lookup() {
  local n=1
  until "$@"; do
    if (( n >= NOTARY_ATTEMPTS )); then
      echo "Apple lookup failed $n times; giving up." >&2
      return 1
    fi
    echo "Apple lookup failed (attempt $n of $NOTARY_ATTEMPTS); retrying in ${NOTARY_RETRY_DELAY}s." >&2
    sleep "$NOTARY_RETRY_DELAY"
    n=$((n + 1))
  done
}

finish_notarization() {
  local dmg="$1" id="$2" result code=0
  echo "Waiting for Apple submission $id"
  # wait may exit nonzero on timeout, rejection or a network outage. Ask for the
  # current status, retrying the lookup, before deciding whether this is retryable.
  if ! result="$(apple_notary wait "$id" --timeout 120m --output-format json)"; then
    result="$(retry_notary_lookup apple_notary info "$id" --output-format json)" || return 1
  fi
  check_notarization "$id" <<< "$result" || code=$?
  case "$code" in
    0)
      xcrun stapler staple "$dmg" || return 1
      xcrun stapler validate "$dmg"
      ;;
    75)
      echo "Apple submission $id is still pending. Re-run the failed job to resume." >&2
      return 75
      ;;
    65)
      echo "Apple rejected submission $id. Fetching the notary log." >&2
      apple_notary log "$id" >&2
      return 65
      ;;
    *)
      echo "Cannot confirm Apple's response for submission $id." >&2
      return 1
      ;;
  esac
}
