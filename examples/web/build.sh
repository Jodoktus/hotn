#!/bin/sh
# Builds the example `fly` for browsers, as one page that needs no other files and no server.
#
#     examples/web/build.sh [page.html]     # target/web/hotn.html if you name no file
#
# Needs python3, and once:
#     rustup target add wasm32-unknown-unknown
#     cargo install wasm-bindgen-cli --version <the version this script asks for>
set -eu
cd "$(dirname "$0")/../.."
target=${CARGO_TARGET_DIR:-target}
page=${1:-$target/web/hotn.html}
version=$(cargo metadata --format-version 1 --locked | python3 -c '
import json, sys
print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "wasm-bindgen"))')
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
    echo "This needs: cargo install wasm-bindgen-cli --version $version" >&2
    exit 1
fi
cargo build --release --example fly --target wasm32-unknown-unknown
out=$target/web/parts
wasm-bindgen --target no-modules --no-typescript --out-dir "$out" "$target/wasm32-unknown-unknown/release/examples/fly.wasm"
# Makes it smaller, if it is there.
if command -v wasm-opt >/dev/null; then
    wasm-opt -Os --all-features "$out/fly_bg.wasm" -o "$out/fly_bg.wasm"
fi
mkdir -p "$(dirname "$page")"
python3 - "$out" "$page" <<'P'
import base64, gzip, sys
out, page = sys.argv[1:]
html = open("examples/web/page.html").read()
glue = open(out + "/fly.js").read()
assert "</script" not in glue
packed = base64.b64encode(gzip.compress(open(out + "/fly_bg.wasm", "rb").read(), 9, mtime=0)).decode()
html = html.replace("/*GLUE*/", glue).replace("/*WASM*/", packed)
open(page, "w").write(html)
print(f"{page}: {len(html) / 1e6:.1f} MB")
P
