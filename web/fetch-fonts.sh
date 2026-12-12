#!/bin/sh
# Puts the CJK fonts into <out>/fonts/<lang>/ for the pages whose game data is in Japanese,
# Korean or Chinese, so that they do not depend on the visitor's system fonts.
#
# The fonts are Noto Sans (SIL Open Font License 1.1) as packaged by Fontsource: variable
# weight, cut into ~120 woff2 slices per font, each with its unicode-range, so a browser only
# downloads the slices holding characters the page shows. Versions and checksums are pinned;
# the archives are cached in target/fonts and checked against them before use.
set -eu
cd "$(dirname "$0")/.."
out=${1:?usage: fetch-fonts.sh <site dir>}
cache=target/fonts
mkdir -p "$cache"

# lang dir | Fontsource package | version | npm integrity
fonts="ja noto-sans-jp 5.3.2 sha512-cTSTDvPrhRmsn1Ks55chkQ364Tem6a0MVrFhgscMPf62CP6+vK27s3mLSZMyB0hwte7HafZ+g1EBtltPZGaJIA==
ko noto-sans-kr 5.3.2 sha512-WdxYhoZ76gVkTyqsRN+9nC+IkfVbeTRmg0lLkm+e7WW4h4bs2wKlRYb8nbbQqKCe+MMwQcYvNgI2vT7lVEsDcw==
zh-CN noto-sans-sc 5.3.2 sha512-mb8U97YKhpQdxfVJMRQr0jVWtP5yXObNSHzKTQ4NzwOd/A20pi0cOl1UFX1ZffqQ+HkBu/WplAZtMN/yjh4P8A==
zh-TW noto-sans-tc 5.3.2 sha512-aNag5M9caPp/WveA3mzC3fjGBDDPoQmV20lDEk9QuXqEb9q7iEyVM095J2RZ8tyagcJVPfShAyKeOHbeljQVBw=="

echo "$fonts" | while read -r lang pkg ver sum; do
    tgz="$cache/$pkg-$ver.tgz"
    if [ ! -f "$tgz" ]; then
        curl -fsSL "https://registry.npmjs.org/@fontsource-variable/$pkg/-/$pkg-$ver.tgz" -o "$tgz.part"
        mv "$tgz.part" "$tgz"
    fi
    got="sha512-$(openssl dgst -sha512 -binary "$tgz" | base64 | tr -d '\n')"
    if [ "$got" != "$sum" ]; then
        rm -f "$tgz"
        echo "checksum mismatch for $pkg-$ver" >&2
        exit 1
    fi
    dest="$out/fonts/$lang"
    tmp=$(mktemp -d)
    tar -xzf "$tgz" -C "$tmp" package/index.css package/LICENSE package/files
    mkdir -p "$dest"
    cp "$tmp"/package/files/*.woff2 "$dest/"
    cp "$tmp/package/LICENSE" "$dest/LICENSE.txt"
    # The slices sit next to the stylesheet here, not in files/. font-display: block rather than
    # Fontsource's swap: with swap, text drawn in the fallback font while a slice loads is drawn
    # as empty boxes (no system CJK font), and Chrome does not always redraw it once the slice is in.
    sed -e 's|url(\./files/|url(./|g' -e 's|font-display: swap|font-display: block|' "$tmp/package/index.css" > "$dest/font.css"
    rm -rf "$tmp"
    echo "fonts/$lang: $(ls "$dest" | grep -c woff2) slices, $(du -sh "$dest" | cut -f1)"
done

# The language picker names every language in itself; cut those few characters into a tiny
# font that every page can load (see tools/label-font.py).
venv=target/fonttools
# A half-restored environment (CI caches restore target/ only in part) is made again from scratch.
if [ "$("$venv/bin/python" -c "import fontTools, brotli; print('ok')" 2>/dev/null)" != ok ]; then
    python3 -m venv --clear "$venv"
    "$venv/bin/python" -m pip install -q --disable-pip-version-check fonttools==4.55.0 brotli==1.1.0
fi
"$venv/bin/python" tools/label-font.py "$out"
test -s "$out/fonts/labels.css" || { echo "fonts/labels.css was not made" >&2; exit 1; }
