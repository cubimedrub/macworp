#!/usr/bin/env bash
# Builds the documentation site with one sub-folder per version, as published on GitHub Pages:
#
#   <output>/dev/       the checked-out revision (the `dev` branch in CI)
#   <output>/vX.Y.Z/    one per release tag that already has docs/book.toml
#   <output>/latest/    copy of the newest release without suffix (`dev` while there is none)
#   <output>/versions.json   list for the version dropdown (docs/assets/version-selector.js)
#   <output>/index.html      redirect to latest/
#
# Needs a full clone with tags, `mdbook` and `mdbook-linkcheck2` on the PATH.
#
# Usage: docs/build-site.sh <output directory>
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: $0 <output directory>" >&2
  exit 2
fi
repository="$(git rev-parse --show-toplevel)"
output="$(mkdir -p "$1" && cd "$1" && pwd)"
scratch="$(mktemp -d)"
trap 'git -C "$repository" worktree prune; rm -rf "$scratch"' EXIT

# Builds the checkout in $1 and copies the result to $output/$2
build() {
  make --directory "$1" docs
  rm -rf "${output:?}/$2"
  cp -R "$1/target/book/html" "$output/$2"
}

build "$repository" dev

latest=""
versions='[{"name": "dev", "path": "dev"}'
# Newest first; suffixed tags (v1.0.0-rc1) are pre-releases and never "latest"
for tag in $(git -C "$repository" tag --list 'v*' | sort -V -r); do
  git -C "$repository" cat-file -e "$tag:docs/book.toml" 2>/dev/null || continue
  git -C "$repository" worktree add --detach "$scratch/$tag" "$tag" >/dev/null
  build "$scratch/$tag" "$tag"
  if [ -z "$latest" ] && [[ "$tag" != *-* ]]; then
    latest="$tag"
  fi
  versions+=", {\"name\": \"$tag\", \"path\": \"$tag\"}"
done

if [ -n "$latest" ]; then
  rm -rf "${output:?}/latest"
  cp -R "$output/$latest" "$output/latest"
  versions+=", {\"name\": \"latest ($latest)\", \"path\": \"latest\"}"
else
  rm -rf "${output:?}/latest"
  cp -R "$output/dev" "$output/latest"
  versions+=", {\"name\": \"latest\", \"path\": \"latest\"}"
fi
echo "$versions]" > "$output/versions.json"
cat > "$output/index.html" <<'HTML'
<!doctype html>
<meta charset="utf-8">
<title>MAcWorP documentation</title>
<meta http-equiv="refresh" content="0; url=latest/">
<a href="latest/">MAcWorP documentation</a>
HTML
