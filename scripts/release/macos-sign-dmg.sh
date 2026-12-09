#!/usr/bin/env bash
# Firma (y, si hay credenciales, notariza y grapa) una DMG ya limpiada por dmg-clean-metadata.sh.
#
# La limpieza reescribe la DMG, así que la firma que puso Tauri se pierde: se vuelve a firmar con
# la identidad Developer ID. La app de dentro ya viene firmada, notarizada y grapada por Tauri.
#
#   macos-sign-dmg.sh <ruta.dmg>
#
# Entradas: APPLE_SIGNING_IDENTITY y, para notarizar, APPLE_ID, APPLE_PASSWORD y APPLE_TEAM_ID.
set -euo pipefail

dmg="${1:?uso: macos-sign-dmg.sh <ruta.dmg>}"

if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "Sin identidad de firma: la DMG queda sin firmar (la app va firmada ad-hoc)."
  exit 0
fi

codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$dmg"
codesign --verify --verbose=2 "$dmg"

if [[ -n "${APPLE_ID:-}" && -n "${APPLE_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
  xcrun notarytool submit "$dmg" \
    --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" \
    --wait --timeout 30m
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
else
  echo "Sin APPLE_ID/APPLE_PASSWORD/APPLE_TEAM_ID: la DMG va firmada pero sin notarizar."
fi
