#!/usr/bin/env bash
# Tag y versión de la release, para $GITHUB_OUTPUT (`tag=…` y `version=…`).
#
#   release-version.sh <tag|branch> <nombre-del-ref> [Cargo.toml]
#
# El tag tiene que coincidir con Cargo.toml: si no, los artefactos y latest.json anunciarían una
# versión y la firma del updater llevaría otra, y todas las actualizaciones se rechazarían.
# Lanzada a mano sobre una rama, manda la versión de Cargo.toml.
set -euo pipefail

ref_type="${1:?tipo de ref (tag|branch)}"
ref_name="${2:?nombre del ref}"
cargo="${3:-Cargo.toml}"

version="$(grep -m1 '^version' "$cargo" | cut -d'"' -f2)"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]]; then
  echo "::error title=Versión::No se pudo leer la versión de $cargo." >&2
  exit 1
fi
if [[ "$ref_type" == tag && "$ref_name" != "v$version" ]]; then
  echo "::error title=Versión::El tag $ref_name no coincide con la versión $version de $cargo." >&2
  exit 1
fi
printf 'tag=v%s\nversion=%s\n' "$version" "$version"
