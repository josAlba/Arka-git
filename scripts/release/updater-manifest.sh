#!/usr/bin/env bash
# Genera el `latest.json` de tauri-plugin-updater (F-34, #56) a partir de las firmas `.sig` que
# subió cada job de release.yml. Escribe el JSON en la salida estándar.
#
#   updater-manifest.sh <versión> <tag> <owner/repo> <carpeta-con-.sig> [notas.md]
#
# Por cada plataforma se publican dos claves: `{os}-{arch}-{instalador}` (la que busca primero el
# plugin) y `{os}-{arch}` (respaldo). Linux solo anuncia la AppImage: los .deb/.rpm los actualiza
# el gestor de paquetes y la app lo detecta (no consulta este manifiesto).
#
# Sale con código 3 si no hay ninguna firma (release sin secretos del updater): no hay manifiesto. Si
# falta alguna, con 1: esa plataforma se quedaría sin actualizaciones.
set -euo pipefail

version="${1:?versión (p. ej. 0.13.0)}"
tag="${2:?tag (p. ej. v0.13.0)}"
repo="${3:?owner/repo}"
sigs="${4:?carpeta con las firmas .sig}"
notes_file="${5:-}"

base="https://github.com/$repo/releases/download/$tag"
prefix="Arka-Git-$version"

# archivo del updater (sin .sig) → "clave-con-instalador clave-de-respaldo"
declare -A platforms=(
  ["$prefix-mac-arm64.app.tar.gz"]="darwin-aarch64-app darwin-aarch64"
  ["$prefix-mac-x64.app.tar.gz"]="darwin-x86_64-app darwin-x86_64"
  ["$prefix-win-setup-x64.exe"]="windows-x86_64-nsis windows-x86_64"
  ["$prefix-win-setup-arm64.exe"]="windows-aarch64-nsis windows-aarch64"
  ["$prefix-linux-x86_64.AppImage"]="linux-x86_64-appimage linux-x86_64"
  ["$prefix-linux-aarch64.AppImage"]="linux-aarch64-appimage linux-aarch64"
)

entries='{}'
found=0
missing=()
for file in "${!platforms[@]}"; do
  sig="$sigs/$file.sig"
  if [[ ! -s "$sig" ]]; then
    missing+=("$file.sig")
    continue
  fi
  found=$((found + 1))
  signature="$(tr -d '\r\n' < "$sig")"
  for key in ${platforms[$file]}; do
    entries="$(jq -c --arg key "$key" --arg url "$base/$file" --arg signature "$signature" \
      '. + {($key): {signature: $signature, url: $url}}' <<<"$entries")"
  done
done

if [[ "$found" -eq 0 ]]; then
  echo "No hay firmas del updater en $sigs: no se genera latest.json." >&2
  exit 3
fi
if [[ ${#missing[@]} -gt 0 ]]; then
  echo "::error title=Updater::Faltan firmas: ${missing[*]}" >&2
  exit 1
fi

notes=""
if [[ -n "$notes_file" && -f "$notes_file" ]]; then
  notes="$(cat "$notes_file")"
fi

jq -n \
  --arg version "$version" \
  --arg notes "$notes" \
  --arg pub_date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --argjson platforms "$entries" \
  '{version: $version, notes: $notes, pub_date: $pub_date, platforms: $platforms}'

echo "latest.json: $found artefactos firmados." >&2
