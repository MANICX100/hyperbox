#!/usr/bin/env bash
# Writes the Homebrew cask or the Scoop manifest of a release into a clone of the tap or the
# bucket. Pass --render as the fifth argument to write release assets without a commit.
#   packaging/publish-manifest.sh homebrew <version> <clone> [SHA256SUMS]   Casks/hyperbox.rb
#   packaging/publish-manifest.sh scoop <version> <clone> [SHA256SUMS]      bucket/hyperbox.json
# Without a SHA256SUMS file it reads the release's.
set -euo pipefail
kind=${1:?homebrew or scoop}
version=${2:?version, e.g. 0.1.0}
clone=${3:?path of the clone}
here=$(cd "$(dirname "$0")" && pwd)
if [ -n "${4:-}" ]; then
  sums=$(cat "$4")
else
  sums=$(curl -sSfL "https://github.com/MANICX100/hyperbox/releases/download/v$version/SHA256SUMS")
fi

case $kind in
  homebrew)
    template=$here/homebrew/hyperbox.rb out=Casks/hyperbox.rb
    files=("macos-arm64:Hyperbox-$version-macos-arm64.dmg" "macos-x86_64:Hyperbox-$version-macos-x86_64.dmg")
    ;;
  scoop)
    template=$here/scoop/hyperbox.json out=bucket/hyperbox.json
    files=("windows-x86_64:Hyperbox-$version-windows-x86_64-Portable.zip" "windows-arm64:Hyperbox-$version-windows-arm64-Portable.zip")
    ;;
  *) echo "unknown kind: $kind" >&2; exit 1 ;;
esac

[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
content=$(<"$template")
content=${content//@VERSION@/$version}
for entry in "${files[@]}"; do
  key=${entry%%:*} file=${entry#*:}
  sum=
  while read -r hash asset; do
    if [[ "$asset" == "$file" ]]; then sum=$hash; break; fi
  done <<<"$sums"
  [[ $sum =~ ^[0-9a-fA-F]{64}$ ]] || { echo "No checksum for $file" >&2; exit 1; }
  content=${content//@SHA_$key@/$sum}
done
if [[ $content =~ @[A-Za-z0-9_-]+@ ]]; then
  echo "a placeholder is left in $out" >&2
  exit 1
fi
if [[ ${5:-} == --render ]]; then
  printf '%s\n' "$content" > "$clone/${out##*/}"
  exit 0
fi
mkdir -p "$clone/$(dirname "$out")"
printf '%s\n' "$content" > "$clone/$out"
cd "$clone"
git add "$out"
if git diff --cached --quiet; then
  echo "$out is already at $version"
  exit 0
fi
git commit -m "hyperbox $version"
echo "committed $out in $clone; check it, then push"
