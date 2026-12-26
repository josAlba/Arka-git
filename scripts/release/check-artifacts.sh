#!/usr/bin/env bash
# Comprueba que están todos los archivos de la release antes de subir ninguno.
#
#   check-artifacts.sh <versión> <carpeta> <0|1: con updater>
set -euo pipefail

version="${1:?versión (p. ej. 0.13.0)}"
dir="${2:?carpeta con los artefactos}"
updater="${3:?1 si la release lleva updater, 0 si no}"
prefix="Arka-Git-$version"

expected=(
  "$prefix-mac-arm64.dmg" "$prefix-mac-x64.dmg"
  "$prefix-win-setup-x64.exe" "$prefix-win-setup-arm64.exe"
  "$prefix-linux-x86_64.AppImage" "$prefix-linux-aarch64.AppImage"
  "$prefix-linux-amd64.deb" "$prefix-linux-arm64.deb"
  "$prefix-linux-x86_64.rpm" "$prefix-linux-aarch64.rpm"
)
if [[ "$updater" == 1 ]]; then
  expected+=(
    "$prefix-mac-arm64.app.tar.gz" "$prefix-mac-arm64.app.tar.gz.sig"
    "$prefix-mac-x64.app.tar.gz" "$prefix-mac-x64.app.tar.gz.sig"
    "$prefix-win-setup-x64.exe.sig" "$prefix-win-setup-arm64.exe.sig"
    "$prefix-linux-x86_64.AppImage.sig" "$prefix-linux-aarch64.AppImage.sig"
  )
fi

missing=0
for name in "${expected[@]}"; do
  if [[ ! -s "$dir/$name" ]]; then
    echo "::error title=Release incompleta::Falta $name o está vacío." >&2
    missing=1
  fi
done
[[ $missing -eq 0 ]] || exit 1
echo "Artefactos completos: ${#expected[@]}."
