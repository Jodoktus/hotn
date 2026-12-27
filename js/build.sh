#!/bin/sh
# Builds the JavaScript package.
#
#     js/build.sh [folder]     # target/js if you name none
#
# Needs npm, and the same as examples/web/build.sh.
set -eu
cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-target}
out=${1:-$target/js}
version=$(cargo metadata --format-version 1 --locked | python3 -c '
import json, sys
found = {p["name"]: p["version"] for p in json.load(sys.stdin)["packages"]}
print(found["wasm-bindgen"], found["hotn"])')
own=${version#* } version=${version% *}
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
    echo "This needs: cargo install wasm-bindgen-cli --version $version" >&2
    exit 1
fi
cargo build --release --locked -p hotn-js --target wasm32-unknown-unknown
mkdir -p "$out"
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir "$out" --out-name hotn "$target/wasm32-unknown-unknown/release/hotn_js.wasm"
# Makes it smaller, if it is there.
if command -v wasm-opt >/dev/null; then
    wasm-opt -Os --all-features "$out/hotn_bg.wasm" -o "$out/hotn_bg.wasm"
fi
# TypeScript from before 5.2 does not know this, and the classes work without it.
grep -v 'Symbol.dispose' "$out/hotn.d.ts" > "$out/hotn.d.ts.new"
mv "$out/hotn.d.ts.new" "$out/hotn.d.ts"
cp js/README.md js/LICENSE "$out"
sed "s/\"0.0.0\"/\"$own\"/" js/package.json > "$out/package.json"
# The same as one file, for npm.
(cd "$out" && rm -f hotn.tgz && mv "$(npm pack --silent)" hotn.tgz)
