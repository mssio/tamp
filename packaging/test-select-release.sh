#!/bin/bash
set -euo pipefail
script="$(cd "$(dirname "$0")" && pwd)/select-release.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
git init -q -b main
git config user.name Test
git config user.email test@example.invalid
mkdir src-tauri
echo '{"version":"0.0.0"}' > src-tauri/tauri.conf.json
git add .
git commit -qm initial
first=$(git rev-parse HEAD)
git tag -a v0.1.0 -m first
git checkout -qb side
git commit --allow-empty -qm side
side=$(git rev-parse HEAD)
git tag v9.0.0
git checkout -q main
git commit --allow-empty -qm later
latest=$(git rev-parse HEAD)

check() {
  git checkout -qf main
  TAG="$1" MERGE_SHA="$2" bash "$script"
  test "$(git rev-parse HEAD)" = "$3"
  test "$(jq -r .version src-tauri/tauri.conf.json)" = "$4"
}
reject() {
  git checkout -qf main
  if TAG="$1" MERGE_SHA="$2" bash "$script"; then
    echo "Unexpectedly accepted $1 $2" >&2
    exit 1
  fi
  test "$(git rev-parse HEAD)" = "$latest"
}
check '' '' "$latest" 0.0.0
check '' "$first" "$first" 0.0.0
check v0.1.0 "$first" "$first" 0.1.0
check v0.1.0 '' "$first" 0.1.0
reject v0.1.0 "$latest"
reject v9.0.0 ''
reject '' "$side"
reject '' HEAD
reject invalid ''
reject v0.2.0 ''
