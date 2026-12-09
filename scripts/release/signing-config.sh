#!/usr/bin/env bash
# Decide qué firmas se activan en esta release y escribe la configuración extra de Tauri
# (`cargo tauri build --config <archivo>`). Sin secretos todo queda desactivado y la release se
# construye como siempre (sin firmar y sin artefactos del updater). Ver
# docs/release/firma-y-actualizaciones.md y ADR-0011.
#
#   signing-config.sh <mac|win|linux> <salida.json>
#
# Entradas (variables de entorno; ninguna es obligatoria y ninguna se imprime):
#   ARKA_HAS_UPDATER_KEY     "true" si existe el secreto TAURI_SIGNING_PRIVATE_KEY.
#   ARKA_UPDATER_PUBKEY      clave pública del updater (variable del repo TAURI_UPDATER_PUBKEY);
#                            si falta, se usa la de src-tauri/tauri.conf.json.
#   WINDOWS_CERT_THUMBPRINT  huella del certificado importado (paso «Certificado de Windows»).
#   ARKA_AZURE_SIGNING       "1" si se instaló trusted-signing-cli (alternativa al .pfx); usa
#                            AZURE_TRUSTED_SIGNING_ENDPOINT, _ACCOUNT y _PROFILE (variables del repo).
#   APPLE_SIGNING_IDENTITY   identidad de firma de macOS (paso «Certificado de Apple»).
#
# Salidas en $GITHUB_ENV (si existe): ARKA_UPDATER=0|1, ARKA_WIN_SIGN=none|pfx|azure,
# ARKA_MAC_SIGN=0|1.
set -euo pipefail

platform="${1:?plataforma (mac|win|linux)}"
out="${2:?archivo de salida}"
conf="src-tauri/tauri.conf.json"

config='{}'
updater=0
win_sign=none
mac_sign=0

# La clave es base64 en una línea: se quitan espacios y el salto final de `gh variable set < archivo`.
pubkey="$(printf '%s' "${ARKA_UPDATER_PUBKEY:-}" | tr -d '[:space:]')"
pubkey_from_var=1
if [[ -z "$pubkey" ]]; then
  pubkey="$(jq -r '.plugins.updater.pubkey // ""' "$conf" | tr -d '[:space:]')"
  pubkey_from_var=0
fi

if [[ "${ARKA_HAS_UPDATER_KEY:-false}" == true ]]; then
  if [[ -n "$pubkey" ]]; then
    updater=1
    config="$(jq -c '.bundle.createUpdaterArtifacts = true' <<<"$config")"
    if [[ "$pubkey_from_var" == 1 ]]; then
      config="$(jq -c --arg k "$pubkey" '.plugins.updater.pubkey = $k' <<<"$config")"
    fi
  else
    echo "::warning title=Updater::Existe TAURI_SIGNING_PRIVATE_KEY pero no hay clave pública (tauri.conf.json ni la variable TAURI_UPDATER_PUBKEY). Se omiten los artefactos del updater."
  fi
elif [[ -n "$pubkey" ]]; then
  echo "::warning title=Updater::Hay clave pública pero falta el secreto TAURI_SIGNING_PRIVATE_KEY: esta release no publicará artefactos del updater."
fi

case "$platform" in
  win)
    if [[ -n "${WINDOWS_CERT_THUMBPRINT:-}" ]]; then
      win_sign=pfx
      config="$(jq -c --arg t "$WINDOWS_CERT_THUMBPRINT" '.bundle.windows += {
        certificateThumbprint: $t,
        digestAlgorithm: "sha256",
        timestampUrl: "http://timestamp.digicert.com",
        tsp: true
      }' <<<"$config")"
    elif [[ "${ARKA_AZURE_SIGNING:-0}" == 1 ]]; then
      win_sign=azure
      # Notación de objeto: la descripción lleva espacios y la forma de cadena se parte por ' '.
      config="$(jq -c \
        --arg e "${AZURE_TRUSTED_SIGNING_ENDPOINT:?}" \
        --arg a "${AZURE_TRUSTED_SIGNING_ACCOUNT:?}" \
        --arg p "${AZURE_TRUSTED_SIGNING_PROFILE:?}" \
        '.bundle.windows.signCommand = {
          cmd: "trusted-signing-cli",
          args: ["-e", $e, "-a", $a, "-c", $p, "-d", "Arka Git", "%1"]
        }' <<<"$config")"
    fi
    ;;
  mac)
    if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
      mac_sign=1
    fi
    ;;
esac

printf '%s\n' "$config" > "$out"

echo "Updater (latest.json + .sig): $([[ $updater == 1 ]] && echo sí || echo no)"
case "$platform" in
  win) echo "Firma de Windows: $win_sign" ;;
  mac) echo "Firma de macOS (Developer ID): $([[ $mac_sign == 1 ]] && echo sí || echo 'no (ad-hoc)')" ;;
esac
echo "Configuración extra de Tauri: $(jq -c 'del(.plugins.updater.pubkey)' "$out")"

if [[ -n "${GITHUB_ENV:-}" ]]; then
  {
    echo "ARKA_UPDATER=$updater"
    echo "ARKA_WIN_SIGN=$win_sign"
    echo "ARKA_MAC_SIGN=$mac_sign"
  } >> "$GITHUB_ENV"
fi
