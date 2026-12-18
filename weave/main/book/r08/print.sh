#!/bin/sh
set -eu
# Freeze publication metadata for byte-for-byte reproduction on this toolchain.
export SOURCE_DATE_EPOCH=1797552000
test "$#" -eq 3 || { echo 'usage: sh main/book/r08/print.sh EDITION MANUAL_RESULTS NEW_DIRECTORY' >&2; exit 2; }
edition=$(CDPATH='' cd -- "$1" && pwd)
manual=$(CDPATH='' cd -- "$2" && pwd)
mkdir "$3"
dest=$(CDPATH='' cd -- "$3" && pwd)
cd "$(dirname -- "$0")/../../.."
kit=main/book/r08
typst --version
(cd "$edition/print" && typst compile --root . --input layout=a4 typst/main.typ "$dest/Main.pdf" && typst compile --root . typst/main.typ "$dest/Letter.pdf")
typst compile --root . manual1/r08/return.typ "$dest/Manual.pdf"
sh "$kit/plates.sh" "$edition" "$dest/figures.json"
node "$kit/plates/attach.mjs" "$edition" "$dest/figures.json" "$manual" "$dest/Main.html"
node "$kit/test/surface.mjs" "$dest/Main.html" illustrated
node main/book/r07/test/surface.mjs "$dest/Main.html"
