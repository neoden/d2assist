#!/bin/sh
# Builds the static site into dist/: the page, its scripts and the WebAssembly core.
# No game data goes in: the page reads it from the player's own install.
set -eu
cd "$(dirname "$0")/.."
out=${1:-dist}

python3 tools/check-i18n.py
node tools/test-storage.mjs
cargo build --release -p d2assist-web --target wasm32-unknown-unknown
wasm=target/wasm32-unknown-unknown/release/d2assist_web.wasm

rm -rf "$out"
mkdir -p "$out"
if command -v wasm-opt >/dev/null 2>&1; then
    wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals "$wasm" -o "$out/d2assist.wasm"
else
    cp "$wasm" "$out/d2assist.wasm"
fi
cp src/app.js src/storage.js web/static/boot.js web/static/worker.js "$out/"
# Interface translations: every catalog in src/i18n, then the lookup code.
{
    printf 'const I18N_MESSAGES = {'
    sep=
    for f in src/i18n/*.json; do
        printf '%s"%s": ' "$sep" "$(basename "$f" .json)"
        cat "$f"
        sep=,
    done
    printf '};\n'
    cat src/i18n.js
} > "$out/i18n.js"

# Cache-busting tag for the scripts and the module.
v=$(cat "$out/d2assist.wasm" "$out"/*.js src/page.html | sha256sum | cut -c1-10)
awk -v v="$v" '{ if ($0 == "<!--SCRIPTS-->") print "<script src=\"i18n.js?v=" v "\"></script>\n<script src=\"storage.js?v=" v "\"></script>\n<script src=\"boot.js?v=" v "\" data-v=\"" v "\"></script>"; else print }' \
    src/page.html > "$out/index.html"
grep -q "boot.js?v=$v" "$out/index.html" || { echo "page.html has no <!--SCRIPTS--> line" >&2; exit 1; }
./web/fetch-fonts.sh "$out"
touch "$out/.nojekyll"
echo "built $out (v=$v)"
ls -l "$out"
