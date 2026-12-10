#!/usr/bin/env bash
# Reads an issue or comment on stdin. If it asks the reader to download code and run it, the way
# the malware comments on issues #835 and #841 did, prints the name of the rule that caught it
# and exits 0. Otherwise exits 1 and prints nothing.
#
# These are patterns, not a judgement: they catch the shapes such comments have taken and miss
# a new one. Treat matches as leads for human review.
# Each rule has cases in test-moderation-check.sh.
set -uo pipefail

text=$(cat)
# A shell command may go on over several lines: a line ending in a backslash, or in a pipe, is
# joined to the next, so that curl ... \ on one line and | bash on the next are one command.
text=${text//$'\r'/}
text=${text//$'\\\n'/ }
# PowerShell also uses a backtick at the end of a continued line.
text=${text//$'`\n'/ }
text=${text//$'|\n'/| }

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
# /usr/bin/env bash), or read by one as a file. The interpreter must run what it reads: an
# interpreter given its program in the command itself reads the download as data, so
# curl ... | python3 -m json.tool, | python3 -c ..., | node -e ... and | bash -c ... are left
# alone. Other options (bash -s, bash --norc, node --no-warnings, a lone -, a -- before the
# script's own options) still leave the download as the program.
runs_download() {
  local after name tok
  local -a words
  after=${1#*|}
  read -r -a words <<<"$after"
  set -- "${words[@]}"
  if [[ "${1:-}" == sudo ]]; then
    shift
    while [[ "${1:-}" == -* ]]; do
      case $1 in -u | -g | -C | -D | -h | -p | -r | -t | -U) shift ;; esac
      shift || true
    done
  fi
  if [[ "${1:-}" == env || "${1:-}" == */env ]]; then
    shift
    while [[ "${1:-}" == -* || "${1:-}" == *=* ]]; do shift; done
  fi
  name=${1:-}
  name=${name##*/}
  name=${name%%[!A-Za-z0-9.]*}
  name=${name,,}
  [[ "$name" =~ ^((ba|z|da|k)?sh|python[0-9.]*|perl|ruby|node)$ ]] || return 1
  shift
  for tok in "$@"; do
    case $tok in
      -- | -) return 0 ;;
      --*)
        # Long options that give the program: node --eval and --print.
        [[ "$name" == node && "$tok" =~ ^--(eval|print)(=|$) ]] && return 1
        ;;
      -?*)
        case $name in
          *sh) [[ "$tok" == *c* ]] && return 1 ;;
          python*) [[ "$tok" == *[cm]* ]] && return 1 ;;
          *) [[ "$tok" == *[eEp]* ]] && return 1 ;;
        esac
        ;;
      *) return 0 ;;
    esac
  done
  return 0
}

while IFS= read -r pipeline; do
  if runs_download "$pipeline"; then
    echo shell-pipe
    exit 0
  fi
done < <(grep -oiE '\b(curl|wget)\b[^|;]*\|[^|;&]*' <<<"$text")
if has '\b(ba|z)?sh[[:space:]]+<\([[:space:]]*(curl|wget)\b'; then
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
