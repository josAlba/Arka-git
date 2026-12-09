#!/usr/bin/env bash
# Extrae del CHANGELOG (Keep a Changelog) la sección de una versión, sin su encabezado ni las
# líneas en blanco de los extremos.
#
#   changelog-notes.sh <versión> [CHANGELOG.md]
set -euo pipefail

version="${1:?versión (p. ej. 0.13.0)}"
file="${2:-CHANGELOG.md}"

awk -v v="$version" '
  /^## \[/ {
    if (inside) exit
    if (index($0, "## [" v "]") == 1) { inside = 1 }
    next
  }
  !inside { next }
  /^[[:space:]]*$/ { if (started) blanks++; next }
  {
    for (; blanks > 0; blanks--) print ""
    started = 1
    print
  }
' "$file"
