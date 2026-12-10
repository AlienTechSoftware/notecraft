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
  what_zh='此处的一条评论已被自动隐藏'
  marker="moderation-check:comment-${COMMENT_ID:-unknown}"
else
  what='This issue was flagged automatically'
  what_zh='此议题已被自动标记'
  marker="moderation-check:issue-${NUMBER}"
fi

# One warning per comment or issue, however often it is edited. Only the workflow's own comments
# count: anyone can write the marker into a comment of theirs to keep the warning away.
if gh api --paginate "repos/${REPO}/issues/${NUMBER}/comments" \
  --jq '.[] | select(.user.login == "github-actions[bot]") | .body' | grep -qF "<!-- ${marker} -->"; then
  echo 'The thread already has the warning.'
  exit 0
fi

body=$(
  cat <<EOF
<!-- ${marker} -->
**${what}: it asks readers to download and run code.** Please do not run commands posted in comments. NoteCraft fixes come as releases and as pull requests, never as a script to paste. If you already ran it, treat the computer as compromised: disconnect it from the network, change your passwords from another device, and scan it. A maintainer will review this, and anything hidden by mistake will be shown again.

**${what_zh}：它要求读者下载并运行代码。** 请不要运行评论中贴出的命令。NoteCraft 的修复只通过正式版本和拉取请求发布，绝不会让你粘贴脚本运行。如果你已经运行了，请把这台电脑视为已被入侵：断开网络，用另一台设备修改密码，并对它进行病毒扫描。维护者会复核此事，误隐藏的内容会被恢复显示。
EOF
)
gh api "repos/${REPO}/issues/${NUMBER}/comments" -f body="$body" >/dev/null
echo 'Posted the warning.'
