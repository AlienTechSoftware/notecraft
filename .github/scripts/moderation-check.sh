#!/usr/bin/env bash
# Reads an issue or comment on stdin. If it asks the reader to download code and run it, the way
# the malware comments on issues #835 and #841 did, prints the name of the rule that caught it
# and exits 0. Otherwise exits 1 and prints nothing.
#
# These are patterns, not a judgement: they catch the shapes such comments have taken and miss
# a new one. The AI moderator in .github/workflows/moderation.yml reads for intent alongside.
# Each rule has cases in test-moderation-check.sh.
set -uo pipefail

text=$(cat)

has() {
  grep -qiE -- "$1" <<<"$text"
}

# PowerShell that fetches something and runs it: Invoke-Expression (iex) or a script block made
# from a download (irm, iwr, WebClient). The download is often built from pieces, so the run
# and the fetch are looked for anywhere in the text, not as one command.
if has '\b(iex|invoke-expression)\b|scriptblock\]::create' &&
  has '\b(irm|iwr|invoke-restmethod|invoke-webrequest|downloadstring|downloadfile|start-bitstransfer)\b|net\.webclient'; then
  echo powershell-download-run
  exit 0
fi

# A download piped straight into a shell or an interpreter, named or by its path (/bin/bash,
# /usr/bin/env bash), or read by one as a file. The interpreter must run what it reads: its
# options are only those that leave stdin as the program (bash -s, python3 -u, a lone -, a
# -- before the script's own options). One that is given its program in the command itself
# reads the download as data: curl ... | python3 -m json.tool, | python3 -c ..., | node -e ...,
# | bash -c ....
pipe='\b(curl|wget)\b[^|;]*\|[[:space:]]*(sudo([[:space:]]+-[^[:space:]]+)*[[:space:]]+)?([^[:space:]|;]*/)?(env[[:space:]]+)?'
then_end="([[:space:]]+--([[:space:]]|\$)|[[:space:]]*(\$|[|;&)\`\"'<>])|[[:space:]]+[^-[:space:]])"
if has "${pipe}(ba|z|da|k)?sh([[:space:]]+-[^[:space:]c|;&]*)*${then_end}" ||
  has "${pipe}python[0-9.]*([[:space:]]+-[^[:space:]cm|;&]*)*${then_end}" ||
  has "${pipe}(perl|ruby|node)([[:space:]]+-[^[:space:]eEnp|;&]*)*${then_end}" ||
  has '\b(ba|z)?sh[[:space:]]+<\([[:space:]]*(curl|wget)\b'; then
  echo shell-pipe
  exit 0
fi

# PowerShell given its script as base64, which hides what it does.
if has '\b(powershell|pwsh)(\.exe)?\b.*[[:space:]]-(e|ec|enc|encodedcommand)[[:space:]]+[a-z0-9+/=]{16,}'; then
  echo encoded-powershell
  exit 0
fi

# Windows' own tools turned into downloaders.
if has '\bmshta(\.exe)?[[:space:]]+(https?|javascript|vbscript):' ||
  has '\bcertutil(\.exe)?\b.*-urlcache' ||
  has '\bbitsadmin(\.exe)?\b.*/transfer'; then
  echo windows-download
  exit 0
fi

# A command name or address built from pieces with PowerShell's format operator, so that the
# word itself never appears: & ("{0}{1}" -f "ie","x") (irm ...). Formatting alone is ordinary
# PowerShell, so it counts only beside something that fetches or runs: a download command, a
# web address, or the call operator & in front of a bracket.
if has "[\"'][^\"']*\{[0-9]\}[^\"']*[\"'][[:space:]]*-f[[:space:]]" &&
  has '\b(irm|iwr|invoke-[a-z]+|downloadstring|downloadfile|start-process)\b|net\.webclient|https?://|&[[:space:]]*\('; then
  echo built-address
  exit 0
fi

exit 1
