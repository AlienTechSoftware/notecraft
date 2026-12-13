#!/usr/bin/env bash
# Install only the missing Ubuntu packages for one hosted CI lane.
set -euo pipefail

usage() {
  echo "usage: bash .github/scripts/linux-deps.sh [--list] build|test|voice|packaging" >&2
  exit 2
}

list=false
if [[ ${1:-} == --list ]]; then
  list=true
  shift
fi
[[ $# == 1 ]] || usage

packages=(
  pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev
  libxrandr-dev libxi-dev libgtk-3-dev libfontconfig1-dev libfreetype-dev
)
runtime=(libvulkan1 mesa-vulkan-drivers)
case "$1" in
  build) ;;
  test) packages+=("${runtime[@]}") ;;
  voice) packages+=("${runtime[@]}" libasound2-dev) ;;
  packaging) packages+=("${runtime[@]}" libasound2-dev file flatpak flatpak-builder appstream-util elfutils zstd zsync) ;;
  *) usage ;;
esac
if [[ "$list" == true ]]; then
  printf '%s\n' "${packages[@]}"
  exit 0
fi

missing=()
for package in "${packages[@]}"; do
  status=$(dpkg-query -W -f='${db:Status-Status}' "$package" 2>/dev/null) || status=missing
  if [[ "$status" != installed ]]; then
    missing+=("$package")
  fi
done

echo "Image: ${ImageOS:-unknown} ${ImageVersion:-unknown}"
echo "Linux dependencies ($1): ${#packages[@]} requested, ${#missing[@]} absent."
if (( ${#missing[@]} )); then
  printf 'Installing %s\n' "${missing[*]}"
  apt_options=(-o Acquire::Retries=2 -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30)
  source_options=()
  download_dependencies() {
    local limit=$1
    sudo timeout --kill-after=20s 5m apt-get "${apt_options[@]}" "${source_options[@]}" \
      -o APT::Update::Error-Mode=any update &&
      sudo timeout --kill-after=20s "$limit" apt-get "${apt_options[@]}" "${source_options[@]}" \
        install --download-only -y --no-install-recommends "${missing[@]}"
  }

  if [[ ${GITHUB_ACTIONS:-} == true && ${ImageOS:-} =~ ^ubuntu(22|24)(-arm64)?$ ]]; then
    # Give the runner's regional mirror a head start, then use Ubuntu's archive if it stalls.
    if ! download_dependencies 8m; then
      echo "::warning::Ubuntu runner mirror failed; trying the official Ubuntu archive."
      case "$(dpkg --print-architecture)" in
        amd64)
          archive=https://archive.ubuntu.com/ubuntu/
          security=https://security.ubuntu.com/ubuntu/
          ;;
        arm64)
          archive=https://ports.ubuntu.com/ubuntu-ports/
          security=$archive
          ;;
        *) echo "No Ubuntu archive fallback for this architecture." >&2; exit 1 ;;
      esac
      sources=$(mktemp --suffix=.list)
      trap 'rm -f -- "$sources"' EXIT
      keyring=/usr/share/keyrings/ubuntu-archive-keyring.gpg
      # noble (24.04) for the test lanes, jammy (22.04) for packaging (issue #913).
      codename=$(. /etc/os-release && echo "${VERSION_CODENAME:-noble}")
      cat >"$sources" <<EOF
deb [signed-by=$keyring] $archive $codename main restricted universe multiverse
deb [signed-by=$keyring] $archive $codename-updates main restricted universe multiverse
deb [signed-by=$keyring] $archive $codename-backports main restricted universe multiverse
deb [signed-by=$keyring] $security $codename-security main restricted universe multiverse
EOF
      source_options=(-o "Dir::Etc::sourcelist=$sources" -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false)
      download_dependencies 20m
    fi
  else
    download_dependencies 20m
  fi

  # Only the download may be retried. Installation uses the complete local archive.
  sudo timeout --kill-after=20s 20m apt-get "${apt_options[@]}" "${source_options[@]}" \
    install --no-download -y --no-install-recommends "${missing[@]}"
fi

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  printf 'Linux setup (%s) on %s: %s/%s packages already installed, %ss elapsed.\n\n' \
    "$1" "${ImageVersion:-unknown}" "$(( ${#packages[@]} - ${#missing[@]} ))" "${#packages[@]}" "$SECONDS" >> "$GITHUB_STEP_SUMMARY"
fi
