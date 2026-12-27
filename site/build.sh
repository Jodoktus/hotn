#!/bin/sh
# Puts the website together in a folder. Needs the same as examples/web/build.sh.
#
#     site/build.sh [folder]     # target/site if you name none
set -eu
cd "$(dirname "$0")/.."
out=${1:-${CARGO_TARGET_DIR:-target}/site}
mkdir -p "$out"
cp -r site/index.html site/*.woff2 site/text-font-license.txt site/scenes docs/images/city.png "$out"
examples/web/build.sh "$out/demo.html"
# The JavaScript package, for pages that load it from here.
js/build.sh "$out/js"
cp js/examples/*.html "$out/js"
