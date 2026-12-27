#!/usr/bin/env bash
set -euo pipefail

app="${1:?uso: macos-verify-app.sh <ruta.app>}"
codesign --verify --deep --strict --verbose=2 "$app"
info="$(codesign -dv --verbose=4 "$app" 2>&1)"
grep -E '^(Signature=|Authority=|TeamIdentifier=)' <<<"$info"

if [[ "$ARKA_MAC_SIGN" == 1 ]]; then
  grep -q '^Authority=Developer ID Application:' <<<"$info"
  if [[ "$ARKA_NOTARIZE" == 1 ]]; then
    xcrun stapler validate "$app"
    spctl --assess --type execute --verbose=2 "$app"
  else
    echo "::warning title=Notarización::App firmada sin credenciales de notarización completas."
  fi
fi
