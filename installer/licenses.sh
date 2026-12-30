#!/usr/bin/env bash
# Collects the license texts of everything in the two programs into target/release/licenses.txt.
# Stops if a library has none. Some leave theirs out of the published package, so installer/licenses
# has copies from the commits they were published from.
set -euo pipefail
cd "$(dirname "$0")/.."
out=target/release/licenses.txt
declare -A seen

# Writes a license text, or where it already is: hundreds of libraries share the same ones.
write_text() {
  local hash
  hash=$(tr -d '\r' < "$1" | sha256sum | cut -c1-64)
  if [ -n "${seen[$hash]:-}" ]; then
    printf '\n---- %s: the same text as %s\n' "$(basename "$1")" "${seen[$hash]}" >> "$out"
  else
    seen[$hash]="$(basename "$1") of $2"
    { printf '\n---- %s\n' "$(basename "$1")"; tr -d '\r' < "$1"; echo; } >> "$out"
  fi
}

{ cat LICENSE; printf '\n\nHotCaps is made with these libraries, and with the Rust standard library, which is at the end.\n'; } > "$out"
packages=$(cargo tree -p hotcaps -p hotcaps-editor -e normal --prefix none --locked --format '{p}|{l}|{r}')
while IFS='|' read -r package license home; do
  read -r name version _ <<< "$package"
  folder=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-${version#v}" | head -1)
  printf '\n\n======== %s %s\nLicense: %s\n%s\n' "$name" "$version" "$license" "$home" >> "$out"
  case $name in
    accesskit*) copies=(installer/licenses/accesskit-*) ;;
    ecolor | eframe | egui* | emath | epaint*) copies=(installer/licenses/egui-*) ;;
    profiling) copies=(installer/licenses/profiling-*) ;;
    *) copies=() ;;
  esac
  mapfile -t files < <(find "$folder" -maxdepth 2 -type f \( -iname '*license*' -o -iname '*licence*' -o -iname 'copying*' \
    -o -iname 'copyright*' -o -iname 'notice*' -o -path '*/fonts/*.txt' \) ! -name '*.rs' | sort)
  files=("${copies[@]}" "${files[@]}")
  if [ ${#files[@]} -eq 0 ]; then
    echo "$name $version has no license text. Add it to installer/licenses." >&2
    exit 1
  fi
  for file in "${files[@]}"; do write_text "$file" "$name $version"; done
done < <(tr -d '\r' <<< "$packages" | sed 's/ (\*)$//' | grep '|' | grep -v '^hotcaps' | sort -u)

printf '\n\n======== The Rust standard library\n' >> "$out"
sed -e 's/<[^>]*>//g' -e 's/&\(lt\|#60\);/</g; s/&\(gt\|#62\);/>/g; s/&quot;/"/g; s/&#3[49];/'"'"'/g; s/&amp;/\&/g' \
  "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" | tr -d '\r' | cat -s >> "$out"
