#!/usr/bin/env bash
# Copia los instaladores de un target a <salida> con el nombre público de la release y, si existen,
# los artefactos del updater (F-34, #56) con su firma `.sig`.
#
#   collect-artifacts.sh <mac|win|linux> <target> <versión> <salida>
#
# Nombres: Arka-Git-<versión>-<so>-<arch>.<ext> (docs/sdd/09-ci-cd-releases.md).
# Updater:  macOS  → Arka-Git-<v>-mac-<arch>.app.tar.gz(.sig)
#           Windows → el propio instalador NSIS (.exe.sig)
#           Linux   → solo la AppImage (.AppImage.sig); .deb/.rpm no se autoactualizan.
set -euo pipefail

platform="${1:?plataforma (mac|win|linux)}"
target="${2:?target (p. ej. aarch64-apple-darwin)}"
version="${3:?versión (p. ej. 0.13.0)}"
out="${4:?carpeta de salida}"

bundle="target/$target/release/bundle"
mkdir -p "$out"

case "$target" in
  aarch64-*) arch=arm64 ;;
  x86_64-*) arch=x64 ;;
  *) echo "Arquitectura desconocida en $target" >&2; exit 1 ;;
esac

# Copia un archivo y su firma del updater, si la hay.
copy() {
  local src="$1" dst="$2" with_sig="${3:-no}"
  cp "$src" "$out/$dst"
  if [[ "$with_sig" == yes && -f "$src.sig" ]]; then
    cp "$src.sig" "$out/$dst.sig"
  fi
}

# Un único archivo que encaje con el patrón (falla si no hay ninguno).
one() {
  local matches=()
  shopt -s nullglob
  # shellcheck disable=SC2206
  matches=($1)
  shopt -u nullglob
  if [[ ${#matches[@]} -eq 0 ]]; then
    echo "No se encontró $1" >&2
    exit 1
  fi
  printf '%s\n' "${matches[0]}"
}

case "$platform" in
  mac)
    copy "$(one "$bundle/dmg/*.dmg")" "Arka-Git-$version-mac-$arch.dmg"
    updater="$bundle/macos/Arka Git.app.tar.gz"
    if [[ -f "$updater.sig" ]]; then
      copy "$updater" "Arka-Git-$version-mac-$arch.app.tar.gz" yes
    fi
    ;;
  win)
    copy "$(one "$bundle/nsis/*-setup.exe")" "Arka-Git-$version-win-setup-$arch.exe" yes
    ;;
  linux)
    deb_arch=$([[ "$arch" == x64 ]] && echo amd64 || echo arm64)
    rpm_arch=$([[ "$arch" == x64 ]] && echo x86_64 || echo aarch64)
    copy "$(one "$bundle/appimage/*.AppImage")" "Arka-Git-$version-linux-$rpm_arch.AppImage" yes
    copy "$(one "$bundle/deb/*.deb")" "Arka-Git-$version-linux-$deb_arch.deb"
    copy "$(one "$bundle/rpm/*.rpm")" "Arka-Git-$version-linux-$rpm_arch.rpm"
    ;;
  *)
    echo "Plataforma desconocida: $platform" >&2
    exit 1
    ;;
esac

ls -la "$out"
