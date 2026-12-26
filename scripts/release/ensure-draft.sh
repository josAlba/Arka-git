#!/usr/bin/env bash
# Deja listo el borrador de la release: lo crea si no existe y falla si ya está publicada, porque
# subir archivos a una release publicada sustituiría los que ya descargan los usuarios.
#
#   ensure-draft.sh <tag> <versión>
#
# Necesita GH_TOKEN con `contents: write` (los borradores no se ven con menos permisos).
set -euo pipefail

tag="${1:?tag (p. ej. v0.13.0)}"
version="${2:?versión (p. ej. 0.13.0)}"

errors="$(mktemp)"
trap 'rm -f "$errors"' EXIT

if draft="$(gh release view "$tag" --json isDraft --jq .isDraft 2>"$errors")"; then
  if [[ "$draft" != true ]]; then
    echo "::error title=Release::$tag ya está publicada: sube la versión en lugar de sustituir sus archivos." >&2
    exit 1
  fi
  echo "Se reutiliza el borrador $tag."
elif grep -qi 'release not found' "$errors"; then
  gh release create "$tag" --draft --title "Arka Git $version" --notes "Borrador generado por CI."
else
  # Un fallo de red no significa que no exista: crear otro duplicaría el borrador.
  cat "$errors" >&2
  exit 1
fi
