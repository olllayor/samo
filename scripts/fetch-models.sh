#!/usr/bin/env bash
# Downloads and checks the model files for some languages, for the command line tool and the tests.
# The app does this itself.   usage: scripts/fetch-models.sh en ru
set -euo pipefail
cd "$(dirname "$0")/.."
[ $# -gt 0 ] || { echo "usage: $0 LANG..." >&2; exit 1; }
mkdir -p models
cargo run -q --release -p samo-cli -- packs "$@" | while read -r file sum url; do
  [ -f "models/$file" ] && continue
  echo "downloading $file"
  curl -fL --progress-bar -o "models/$file.gz" "$url"
  echo "$sum  models/$file.gz" | shasum -a 256 -c - >/dev/null
  gunzip -f "models/$file.gz"
done
