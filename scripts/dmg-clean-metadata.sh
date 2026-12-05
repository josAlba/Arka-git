#!/usr/bin/env bash
# Elimina .VolumeIcon.icns de una DMG de macOS para que nunca aparezca en Finder,
# incluso con archivos ocultos visibles. Reescribe la DMG comprimida conservando
# el resto del contenido y el layout de Finder.
set -euo pipefail

dmg="${1:?uso: dmg-clean-metadata.sh <ruta.dmg>}"

work="$(mktemp -d)"
mount="$(mktemp -d)"
cleanup() {
  hdiutil detach "$mount" -force >/dev/null 2>&1 || true
  rm -rf "$work" "$mount"
}
trap cleanup EXIT

# La DMG original es comprimida (UDZO) y no se puede montar en escritura.
rw="$work/rw.dmg"
hdiutil convert "$dmg" -format UDRW -o "$rw" >/dev/null
hdiutil attach "$rw.dmg" -mountpoint "$mount" -nobrowse -noautoopen >/dev/null

# El icono de volumen no es contenido del usuario y Tauri lo deja visible en
# algunas versiones de Finder. Se elimina por completo.
rm -f "$mount/.VolumeIcon.icns"
# Quita el atributo de icono personalizado del volumen para que macOS use el genérico.
SetFile -a c "$mount" >/dev/null 2>&1 || true
sync

hdiutil detach "$mount" >/dev/null
trap - EXIT

out="$work/final.dmg"
hdiutil convert "$rw.dmg" -format UDZO -imagekey zlib-level=9 -o "$out" >/dev/null
hdiutil verify "$out" >/dev/null

mv "$out" "$dmg"
rm -rf "$work" "$mount"
echo "DMG limpia: $dmg"
