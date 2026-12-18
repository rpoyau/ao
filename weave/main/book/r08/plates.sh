#!/bin/sh
# Materialize the original figure resources for the offline reader.
set -eu
if [ "$#" -ne 2 ]; then
  echo 'usage: sh main/book/r08/plates.sh EDITION_DIR NEW_PLATES_JS' >&2
  exit 2
fi
exec node "$(dirname "$0")/plates/render.mjs" "$1" "$2"
