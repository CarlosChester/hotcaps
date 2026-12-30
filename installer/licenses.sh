#!/usr/bin/env bash
# Collects the license texts of every library in the two programs into target/release/licenses.txt.
set -euo pipefail
cd "$(dirname "$0")/.."
out=target/release/licenses.txt
echo "Layerkey is made with these libraries." > "$out"
cargo tree -p layerkey -p layerkey-editor -e normal --prefix none --locked --format '{p}|{l}|{r}' |
  tr -d '\r' | sed 's/ (\*)$//' | grep -v '^layerkey' | grep '|' | sort -u |
  while IFS='|' read -r package license home; do
    read -r name version _ <<< "$package"
    folder=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-${version#v}" | head -1)
    printf '\n\n======== %s %s\nLicense: %s\n%s\n' "$name" "$version" "$license" "$home" >> "$out"
    # Some libraries only name their license. The fonts have theirs in a folder of their own.
    find "$folder" -maxdepth 2 -type f \( -iname 'license*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'ofl*' -o -iname 'ufl*' \) |
      sort | while read -r file; do printf '\n---- %s\n' "$(basename "$file")" >> "$out"; cat "$file" >> "$out"; done
  done
