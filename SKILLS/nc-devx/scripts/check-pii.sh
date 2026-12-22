#!/bin/bash
# NoteCraft PII Scanner - Checks for personally identifiable information
# Run: bash SKILLS/nc-devx/scripts/check-pii.sh [--fix] [base-ref]
#
# What it scans, and where the content comes from:
#   base-ref given (e.g. origin/main): the files changed against that ref,
#     read from their COMMITTED content at HEAD (git show HEAD:<file>).
#     A commit that adds PII is caught even if the worktree file was
#     restored to clean content afterwards. The file list itself comes
#     from a two-commit diff (base..HEAD), not from the worktree: a
#     one-arg `git diff <base>` compares base to the worktree, so a
#     fully restored worktree would list nothing and the scan would
#     never run.
#   no argument: the staged files, read from the INDEX (git show :<file>),
#     not from the worktree.
#   --fix: same scan as no argument, plus fix guidance after reporting.
# The scan never reads worktree files inside a git repo: worktree content
# is not what gets committed or pushed.

# PII patterns to detect
# Project-specific patterns (add your own as needed):
PII_PATTERNS=(
    # Prevent known personal emails - update with project-specific emails
    # "person@domain"                # Template: replace with actual email to block
    "[0-9]{3}-[0-9]{2}-[0-9]{4}"  # SSN-like pattern (###-##-####)
)

FIX_MODE=false
BASE_REF=""
if [[ "$1" == "--fix" ]]; then
    FIX_MODE=true
elif [[ -n "$1" ]]; then
    BASE_REF="$1"
fi

# Determine what to scan, and where its content comes from.
SCAN_MODE="worktree"  # head | index | worktree
if git rev-parse --git-dir > /dev/null 2>&1; then
    if [[ -n "$BASE_REF" ]]; then
        # Called by the pre-push hook and by CI: scan the changes against
        # the base ref. Fail closed if the ref is missing: scanning the
        # wrong set (or nothing) would silently pass PII through.
        # An all-zero base is how GitHub reports "no previous commit" on a
        # first push; scan the whole tree against the empty tree instead.
        if [[ "$BASE_REF" =~ ^0+$ ]]; then
            BASE_REF=$(git hash-object -t tree /dev/null)
        fi
        if ! git rev-parse --verify --quiet "$BASE_REF" > /dev/null 2>&1; then
            echo "check-pii: base ref '$BASE_REF' not found. Run 'git fetch origin' and try again." >&2
            exit 1
        fi
        FILES=$(git diff "$BASE_REF" HEAD --name-only)
        SCAN_MODE="head"
    else
        # Called from pre-commit: scan staged files, from the index.
        FILES=$(git diff --cached --name-only)
        SCAN_MODE="index"
    fi
else
    # Not in git repo: scan current directory
    FILES=$(find . -type f -name "*.md" -o -name "*.rs" -o -name "*.sh" -o -name "*.ps1" | grep -v "\.git" | grep -v "target" | grep -v "node_modules")
fi

if [[ -z "$FILES" ]]; then
    echo "✓ No files to scan"
    exit 0
fi

FOUND_ISSUES=0
ISSUES_FILE=$(mktemp)

# Scan each file
while IFS= read -r file; do
    [[ -z "$file" ]] && continue

    # Fetch the content to scan. Inside a git repo this is the committed
    # (HEAD) or staged (index) content, never the worktree file.
    scan_target="$file"
    tmp_file=""
    if [[ "$SCAN_MODE" == "head" ]]; then
        tmp_file=$(mktemp)
        if ! git show "HEAD:$file" > "$tmp_file" 2>/dev/null; then
            rm -f "$tmp_file"
            continue  # deleted at HEAD: nothing to push for this path
        fi
        scan_target="$tmp_file"
    elif [[ "$SCAN_MODE" == "index" ]]; then
        tmp_file=$(mktemp)
        if ! git show ":$file" > "$tmp_file" 2>/dev/null; then
            rm -f "$tmp_file"
            continue  # removed from the index
        fi
        scan_target="$tmp_file"
    else
        [[ ! -f "$file" ]] && continue
    fi

    # Skip binary files
    if file "$scan_target" | grep -q "binary"; then
        [[ -n "$tmp_file" ]] && rm -f "$tmp_file"
        continue
    fi

    # Check each pattern. The patterns are written as extended regex
    # (unescaped {n,m} intervals), so grep needs -E: plain grep reads
    # them as basic regex, where "{3}" is literal text and an SSN
    # would never match.
    for pattern in "${PII_PATTERNS[@]}"; do
        if grep -Eq "$pattern" "$scan_target" 2>/dev/null; then
            echo "$file: Found '$pattern'" >> "$ISSUES_FILE"
            FOUND_ISSUES=$((FOUND_ISSUES + 1))
        fi
    done
    [[ -n "$tmp_file" ]] && rm -f "$tmp_file"
done <<< "$FILES"

if [[ $FOUND_ISSUES -gt 0 ]]; then
    echo "❌ PII Issues Found:"
    echo ""
    cat "$ISSUES_FILE"
    echo ""

    if [[ "$FIX_MODE" == true ]]; then
        echo "Attempting to fix PII issues..."
        # Note: Automated fixing is risky. Better to show and let user fix.
        # This just informs them of the issue.
        echo ""
        echo "To fix:"
        echo "  1. Edit the files listed above"
        echo "  2. Remove or replace sensitive data"
        echo "  3. Re-stage the changes: git add <file>"
        echo "  4. Re-commit or re-push"
    else
        echo "To auto-check before committing:"
        echo "  git commit  # Will run pre-commit hook"
        echo ""
        echo "To manually scan:"
        echo "  bash SKILLS/nc-devx/scripts/check-pii.sh"
        echo ""
        echo "To fix and retry:"
        echo "  1. Edit the files and remove PII"
        echo "  2. git add <file>"
        echo "  3. git commit (or git push)"
    fi

    rm -f "$ISSUES_FILE"
    exit 1
else
    echo "✓ No PII detected"
    rm -f "$ISSUES_FILE"
    exit 0
fi
