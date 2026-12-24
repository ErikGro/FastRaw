#!/usr/bin/env bash
# Downloads the raw files for the sample tests into samples/raw. They are public domain (CC0), from
# https://raw.pixls.us, and too large for the repository.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p raw

# Git for Windows has only sha256sum, older versions of macOS only shasum.
sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

while read -r id name checksum; do
  file="raw/$name"
  if [[ -f $file && $(sha256 "$file") == "$checksum" ]]; then
    continue
  fi
  echo "Downloading $name"
  curl --fail --silent --show-error --location --retry 3 --retry-all-errors --max-time 600 \
    --output "$file.part" "https://raw.pixls.us/getfile.php/$id/nice/$name"
  if [[ $(sha256 "$file.part") != "$checksum" ]]; then
    echo "$name doesn't have the expected checksum" >&2
    exit 1
  fi
  mv "$file.part" "$file"
done <<'SAMPLES'
4662 canon_r6.cr3 81fab349ae9080fd0172583b7fd5ea36806e95ffa434909d2ccc6527dde34ee6
6932 sony_a7iv.arw 73c79fd9fbd73dff89548b611aaedc3c5a7e3412ec190c23881ea8434ff2214c
8846 sony_a7v.arw 4e3a99cbcf2a348decaf3ca68c5de22b7a05eaa590f4e9184735c1f9c45213a7
3582 nikon_z6.nef c079345fc93f53a4f0d322f8ddaae505f920c36015f25b58befccaa61db1af31
4160 nikon_z6ii.nef 1b67d15817dbd4143a1f1089e2f09e319a2a2327c124e2643284509dd7621030
7853 leica_m10r.dng ba35d25d521c7ddbc4feca69c8cdbe071ac65dcd6cf2c93374391bf6f3662b8d
SAMPLES
