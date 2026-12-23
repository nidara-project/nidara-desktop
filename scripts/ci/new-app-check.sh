#!/bin/bash
# Creates one app of each shape with `nidara-new-app` and holds it to what its own AGENTS.md
# asks: formatted, no warning, its tests pass. A template is not code any build reaches.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
new="$root/toolkit/new-app/nidara-new-app"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/toolkit/target}"

for bad in '¡!' 'a"b' '{name}'; do
  if "$new" "$bad" --dir "$work/bad" >/dev/null 2>&1; then
    echo "new-app-check: accepted the name $bad"; exit 1
  fi
done
for shape in window sidebar document; do
  app="$work/$shape"
  # A name with what sed, a shell and a launcher could each trip on.
  "$new" "Tom & Ana's día / 1" --shape "$shape" --id "check-$shape" --dir "$app" >/dev/null
  if "$new" Other --dir "$app" >/dev/null 2>&1; then
    echo "new-app-check: wrote over an app"; exit 1
  fi
  if grep -rnE '@(ID|NAME|KIT)@' "$app" --exclude-dir=.git; then
    echo "new-app-check: $shape was left with something to fill in"; exit 1
  fi
  # An agent finds how to make an app in it, whichever folder it looks in.
  if ! cmp -s "$app/.claude/skills/nidara-app/SKILL.md" "$root/.claude/skills/nidara-app/SKILL.md"; then
    echo "new-app-check: $shape has no nidara-app skill of its own"; exit 1
  fi
  # The kit's own versions, so nothing is downloaded that the kit's build did not.
  cp "$root/toolkit/Cargo.lock" "$app/"
  bash -n "$app/packaging/PKGBUILD"
  if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$app/data/check-$shape.desktop"
  fi
  (cd "$app" && cargo fmt --check &&
    cargo clippy --quiet --all-targets -- -D warnings && NK_PICTURES="$app/pictures" cargo test --quiet)
  if ! ls "$app"/pictures/*.dark.png >/dev/null 2>&1; then
    echo "new-app-check: $shape has no pictures"; exit 1
  fi
done
echo "new-app-check: ok — every shape is created, builds and passes its tests"
