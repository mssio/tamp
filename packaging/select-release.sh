#!/bin/bash
# Start from the dispatch commit on main, with full history and tags.
set -euo pipefail
main=$(git rev-parse HEAD)
target=${MERGE_SHA:-}
if [[ -n "$target" && ! "$target" =~ ^[0-9a-f]{40}$ ]]; then
  echo "Expected a full merge commit SHA" >&2
  exit 1
fi
if [[ -n "${TAG:-}" ]]; then
  [[ "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid release tag" >&2; exit 1; }
  tagged=$(git rev-parse --verify "refs/tags/$TAG^{commit}")
  if [[ -n "$target" && "$target" != "$tagged" ]]; then
    echo "Release tag does not match the requested merge commit" >&2
    exit 1
  fi
  target=$tagged
fi
target=${target:-$main}
git merge-base --is-ancestor "$target" "$main" || {
  echo "Refusing to sign a commit outside main history" >&2
  exit 1
}
git checkout --detach "$target"
if [[ -n "${TAG:-}" ]]; then
  file=src-tauri/tauri.conf.json
  jq --arg version "${TAG#v}" '.version = $version' "$file" > "$file.tmp"
  mv "$file.tmp" "$file"
fi
