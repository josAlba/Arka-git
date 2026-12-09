#!/usr/bin/env bash
# Importa el certificado «Developer ID Application» (.p12 en base64) en un llavero temporal del
# runner para que Tauri firme la app y este workflow pueda volver a firmar la DMG después de
# limpiarla. Sin APPLE_CERTIFICATE no hace nada (la app sigue con firma ad-hoc).
#
# Entradas: APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD, APPLE_SIGNING_IDENTITY (opcional),
#           RUNNER_TEMP, GITHUB_ENV.
# Salidas en $GITHUB_ENV: APPLE_SIGNING_IDENTITY y ARKA_KEYCHAIN.
set -euo pipefail

if [[ -z "${APPLE_CERTIFICATE:-}" ]]; then
  echo "Sin APPLE_CERTIFICATE: la app se firma ad-hoc (como hasta ahora)."
  exit 0
fi
if [[ -z "${APPLE_CERTIFICATE_PASSWORD:-}" ]]; then
  echo "::error title=Firma de macOS::Existe APPLE_CERTIFICATE pero falta APPLE_CERTIFICATE_PASSWORD."
  exit 1
fi

keychain="$RUNNER_TEMP/arka-signing.keychain-db"
keychain_password="$(uuidgen)"
cert="$RUNNER_TEMP/arka-certificate.p12"

printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$cert"
security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$cert" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" \
  -T /usr/bin/codesign -T /usr/bin/productsign -T /usr/bin/security
rm -f "$cert"
# Sin esto, codesign pediría permiso de acceso a la clave (y el runner se quedaría esperando).
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
# El llavero temporal va primero en la lista de búsqueda, conservando los del sistema.
# shellcheck disable=SC2046
security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')

identity="${APPLE_SIGNING_IDENTITY:-}"
if [[ -z "$identity" ]]; then
  identity="$(security find-identity -v -p codesigning "$keychain" \
    | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -n1)"
fi
if [[ -z "$identity" ]]; then
  echo "::error title=Firma de macOS::El certificado no contiene una identidad «Developer ID Application»."
  exit 1
fi

{
  echo "APPLE_SIGNING_IDENTITY=$identity"
  echo "ARKA_KEYCHAIN=$keychain"
} >> "$GITHUB_ENV"
echo "Certificado importado. Identidad: $identity"
