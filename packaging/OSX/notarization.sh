#!/usr/bin/env bash
# Sourced by package.sh and the macOS packaging workflow with set -euo pipefail.
# Bind Apple's IDs to the exact pre-stapling files retained by Actions.
NOTARY_UUID='^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\z'
# A receipt lists every submission of the same signed files, oldest first, with the time it was
# sent. A receipt saved before times were recorded holds one ID and counts as sent at time 0.
NOTARY_SUBMISSIONS='def submissions:
  if type == "object" and has("submissions") then .submissions
  else [{id: .id, submitted: 0}] end;'

notary_time() {
  if [[ -n "${1:-}" ]]; then
    [[ "$1" =~ ^[0-9]+$ ]] || return 1
    printf '%s\n' "$1"
  else
    date +%s
  fi
}

# Usage: save_submission <dmg> <zip> [now] < notarytool submit JSON
save_submission() {
  [[ $# == 2 || $# == 3 ]] || return 1
  local hashes now
  now="$(notary_time "${3:-}")" || return 1
  hashes="$(shasum -a 256 "$1" "$2")" || return 1
  jq -es --arg uuid "$NOTARY_UUID" --arg hashes "$hashes" --argjson now "$now" '
    select(length == 1) | .[0].id |
    select(test($uuid; "i")) |
    {hashes: $hashes, submissions: [{id: ., submitted: $now}]}'
}

# Print the receipt's submission IDs, oldest first, once both file hashes still match.
read_submission() {
  [[ $# == 3 ]] || return 1
  local hashes
  hashes="$(shasum -a 256 "$1" "$2")" || return 1
  jq -ers --arg uuid "$NOTARY_UUID" --arg hashes "$hashes" "$NOTARY_SUBMISSIONS"'
    select(length == 1) | .[0] | select(.hashes == $hashes) | submissions |
    select(length > 0 and all(.[]; (.id | type) == "string" and (.id | test($uuid; "i")))) |
    .[].id' "$3"
}

# Usage: add_submission <dmg> <zip> <receipt> [now] < notarytool submit JSON
# Print the receipt with one more submission of the same files.
add_submission() {
  [[ $# == 3 || $# == 4 ]] || return 1
  local now
  now="$(notary_time "${4:-}")" || return 1
  read_submission "$1" "$2" "$3" > /dev/null || return 1
  jq -es --arg uuid "$NOTARY_UUID" --argjson now "$now" --slurpfile receipt "$3" "$NOTARY_SUBMISSIONS"'
    select(length == 1) | .[0].id | select(type == "string" and test($uuid; "i")) as $id |
    $receipt[0] | (submissions | map(.id)) as $ids |
    select($ids | index($id) | not) |
    {hashes: .hashes, submissions: (submissions + [{id: $id, submitted: $now}])}'
}

newest_submission_time() {
  [[ $# == 1 ]] || return 1
  jq -er "$NOTARY_SUBMISSIONS"' submissions | map(.submitted) | max' "$1"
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

# Usage: query_notarization <id>
# Print Apple's status response. A call that does not answer within NOTARY_QUERY_TIMEOUT
# seconds (default 120) is stopped and returns 124, so a hung connection cannot hold the job.
query_notarization() {
  local limit="${NOTARY_QUERY_TIMEOUT:-120}" out pid waited=0 status=0
  out="$(mktemp)" || return 1
  apple_notary info "$1" --output-format json > "$out" 2>&1 < /dev/null &
  pid=$!
  while kill -0 "$pid" 2> /dev/null; do
    if (( waited >= limit )); then
      pkill -P "$pid" 2> /dev/null || true
      kill "$pid" 2> /dev/null || true
      wait "$pid" 2> /dev/null || true
      rm -f "$out"
      echo "notarytool info did not answer within ${limit}s"
      return 124
    fi
    sleep 1
    waited=$((waited + 1))
  done
  wait "$pid" || status=$?
  cat "$out"
  rm -f "$out"
  return "$status"
}

# Usage: next_notary_step <receipt> <now> <resubmit seconds> < "<id> <check_notarization code>" lines
# Decide what follows one round of status checks, one line per submission in the receipt.
# Apple binds its ticket to the signed file, so an Accepted verdict for any submission of the
# same file lets the job staple. A verdict of Invalid or Rejected applies to the same file, so
# it stops the job. Once the newest submission has waited the resubmit time, send the file again:
# one stuck submission must not hold the job (issue #983).
next_notary_step() {
  [[ $# == 3 && -r "$1" && "$2" =~ ^[0-9]+$ && "$3" =~ ^[0-9]+$ ]] || return 1
  jq -nr --argjson now "$2" --argjson after "$3" --slurpfile receipt "$1" \
    --rawfile lines /dev/stdin "$NOTARY_SUBMISSIONS"'
    def first_with($results; $code): [$results[] | select(.code == $code) | .id] | .[0];
    ($receipt | select(length == 1) | .[0] | submissions) as $subs |
    ($subs | map(.id)) as $ids |
    [$lines | split("\n")[] | select(length > 0) | split(" ") | {id: .[0], code: .[1]}] as $results |
    ($results | map(.id)) as $seen |
    ([$seen[] | select(. as $s | $ids | index($s) | not)] | .[0]) as $unknown |
    if $unknown != null then "error " + $unknown
    elif ($seen | length) != ($ids | length) or ($ids - $seen) != [] then "error"
    elif first_with($results; "0") != null then "staple " + first_with($results; "0")
    elif first_with($results; "65") != null then "rejected " + first_with($results; "65")
    elif any($results[]; .code != "75") then
      "error " + ([$results[] | select(.code != "75") | .id] | .[0])
    elif $now - ($subs | map(.submitted) | max) >= $after then "resubmit"
    else "wait" end'
}

# Usage: finish_notarization <dmg> <zip> <receipt>
# Wait for Apple's verdict on every submission in the receipt, resubmitting the same signed DMG
# when the newest submission stays in progress, then staple and validate the ticket.
finish_notarization() {
  local dmg="$1" zip="$2" receipt="$3" id ids result query_exit code results step remaining submitted submit_exit
  local wait_seconds=$(( ${NOTARY_WAIT_MINUTES:-180} * 60 ))
  local resubmit_seconds=$(( ${NOTARY_RESUBMIT_MINUTES:-60} * 60 ))
  local deadline=$((SECONDS + wait_seconds)) rounds=0
  ids="$(read_submission "$dmg" "$zip" "$receipt")" || {
    echo "The notarization receipt does not match the signed files." >&2
    return 1
  }
  echo "Waiting for Apple submissions: $(paste -sd ' ' - <<< "$ids")"
  while :; do
    results=''
    while IFS= read -r id; do
      query_exit=0
      result="$(query_notarization "$id")" || query_exit=$?
      code=0
      if (( query_exit == 124 )); then
        echo "[$(date -u +%T) UTC] $result for $id; checking again" >&2
        code=75
      elif (( query_exit != 0 )); then
        echo "[$(date -u +%T) UTC] Status query for $id failed with exit $query_exit:" >&2
        printf '%s\n' "$result" >&2
        check_notarization "$id" "$query_exit" <<< "$result" || code=$?
      else
        echo "[$(date -u +%T) UTC] Apple status for $id:" \
          "$(jq -r '.status // "unknown"' <<< "$result" 2> /dev/null || echo unreadable)"
        check_notarization "$id" "$query_exit" <<< "$result" || code=$?
      fi
      results+="$id $code"$'\n'
    done <<< "$ids"
    step="$(next_notary_step "$receipt" "$(date +%s)" "$resubmit_seconds" <<< "$results")" || step=error
    case "$step" in
      staple\ *)
        echo "Apple accepted submission ${step#staple }."
        break
        ;;
      rejected\ *)
        id="${step#rejected }"
        echo "Apple rejected submission $id. Fetching the notary log." >&2
        apple_notary log "$id" >&2 || true
        return 65
        ;;
      resubmit)
        # No new upload once the wait is over: it could not be checked before the job ends.
        if (( deadline - SECONDS > 0 )); then
          echo "No verdict after $((resubmit_seconds / 60)) minutes. Sending the same signed DMG again."
          submit_exit=0
          submitted="$(apple_notary submit "$dmg" --output-format json 2> "$receipt.err" < /dev/null)" ||
            submit_exit=$?
          if (( submit_exit == 0 )); then
            rm -f "$receipt.err"
            # Apple has the upload now, so a receipt that cannot be written must stop the job
            # rather than send the file yet again.
            add_submission "$dmg" "$zip" "$receipt" <<< "$submitted" > "$receipt.new" || {
              rm -f "$receipt.new"
              echo "Cannot record the new submission. Apple returned: $submitted" >&2
              return 1
            }
            mv -f "$receipt.new" "$receipt" || return 1
            ids="$(read_submission "$dmg" "$zip" "$receipt")" || return 1
            echo "Submitted $(tail -n 1 <<< "$ids"); waiting on: $(paste -sd ' ' - <<< "$ids")"
          else
            cat "$receipt.err" >&2
            # Retry only the network failures a status check also retries; stop on any other.
            code=0
            check_notarization "" "$submit_exit" < "$receipt.err" || code=$?
            rm -f "$receipt.err"
            if (( code != 75 )); then
              echo "Cannot send the DMG to Apple again." >&2
              return 1
            fi
            echo "The new submission lost the network; the next check tries again." >&2
          fi
        fi
        ;;
      wait) ;;
      *)
        echo "Cannot confirm Apple's response for submission ${step#error}." >&2
        return 1
        ;;
    esac
    remaining=$((deadline - SECONDS))
    if (( remaining <= 0 )); then
      echo "Apple has not answered submissions $(paste -sd ' ' - <<< "$ids")." >&2
      echo "Recent submissions for this team, as Apple reports them:" >&2
      apple_notary history --output-format json 2>&1 |
        jq -r '.history[:10][] | "\(.createdDate) \(.id) \(.status) \(.name)"' >&2 || true
      echo "Notarization is still unconfirmed when the wait ends." >&2
      return 75
    fi
    rounds=$((rounds + 1))
    if (( rounds % 15 == 0 )); then
      echo "Still waiting for Apple, $(( (wait_seconds - remaining) / 60 )) minutes so far."
    fi
    sleep "$((remaining < 60 ? remaining : 60))"
  done
  xcrun stapler staple "$dmg" || return 1
  xcrun stapler validate "$dmg"
}
