#!/usr/bin/env bash
# Run by .github/workflows/moderation.yml for a new or edited issue or comment. When
# moderation-check.sh catches it, hides the comment (an issue body cannot be hidden) and posts
# one warning on the thread. Hiding is reversible: a maintainer can show the comment again.
#
# Environment: REPO (owner/name), NUMBER (the issue or pull request), TITLE and BODY (the text),
# COMMENT_ID and COMMENT_NODE (empty for an issue body), GH_TOKEN.
set -euo pipefail
: "${REPO:?}" "${NUMBER:?}"

if ! rule=$(printf '%s\n%s' "${TITLE:-}" "${BODY:-}" | bash .github/scripts/moderation-check.sh); then
  echo 'Nothing to hide.'
  exit 0
fi
echo "::warning::Caught by the ${rule} rule of moderation-check.sh."

if [[ -n "${COMMENT_NODE:-}" ]]; then
  gh api graphql \
    -f query='mutation($id: ID!) { minimizeComment(input: {subjectId: $id, classifier: SPAM}) { minimizedComment { isMinimized } } }' \
    -f id="$COMMENT_NODE" >/dev/null
  what='A comment here was hidden automatically'
  marker="moderation-check:comment-${COMMENT_ID:-unknown}"
else
  what='This issue was flagged automatically'
  marker="moderation-check:issue-${NUMBER}"
fi

# One warning per comment or issue, however often it is edited. Only the workflow's own comments
# count: anyone can write the marker into a comment of theirs to keep the warning away. If the
# comments cannot be read, stop: a failed lookup is not proof that no warning was posted.
if ! warned=$(gh api --paginate "repos/${REPO}/issues/${NUMBER}/comments" \
  --jq '.[] | select(.user.login == "github-actions[bot]") | .body'); then
  echo '::error::Could not read the comments to look for an earlier warning; posted none.'
  exit 1
fi
if grep -qF "<!-- ${marker} -->" <<<"$warned"; then
  echo 'The thread already has the warning.'
  exit 0
fi

body=$(
  cat <<EOF
<!-- ${marker} -->
**${what}: it asks readers to download and run code.** Please do not run commands posted in comments. NoteCraft fixes come as releases and as pull requests, never as a script to paste. If you already ran it, treat the computer as compromised: disconnect it from the network, change your passwords from another device, and scan it. A maintainer will review this, and anything hidden by mistake will be shown again.

EOF
)
gh api "repos/${REPO}/issues/${NUMBER}/comments" -f body="$body" >/dev/null
echo 'Posted the warning.'
