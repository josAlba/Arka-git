#!/usr/bin/env bash
# Lanza Arka Git en modo smoke y captura una imagen por paso.
# Uso: scripts/smoke.sh <ejecutable> <carpeta-salida> <carpeta-datos>
# Capturas: ARKA_SMOKE_SHOTS=1 → pantalla completa (solo CI, máquina vacía);
#           ARKA_SMOKE_SHOTS=window → solo la ventana de Arka (macOS, seguro en local).
# La app imprime "ARKA_SMOKE_STEP <nombre>" tras cada paso y espera 2,5 s: aquí se hace la captura.
set -uo pipefail
APP="$1"; OUT="$2"; DATA="$3"
mkdir -p "$OUT"

# Modo "window" en macOS: compila una vez el helper que localiza la ventana de Arka.
WINDOW_ID_BIN="$OUT/.window-id"
if [[ "${ARKA_SMOKE_SHOTS:-0}" == "window" && "$(uname -s)" == Darwin ]]; then
  swiftc -O "$(dirname "$0")/macos/window-id.swift" -o "$WINDOW_ID_BIN" 2>/dev/null || echo "aviso: no se pudo compilar el helper de ventana"
fi

shot() {
  # Privacidad: la captura es de pantalla completa, así que solo se hace si se pide (CI, máquina vacía).
  local mode="${ARKA_SMOKE_SHOTS:-0}"
  [[ "$mode" == "1" || "$mode" == "window" ]] || return 0
  local file="$OUT/$1.png"
  # ARKA_SMOKE_SHOTS=window (macOS): captura solo la ventana de Arka, apto para usar en local.
  if [[ "$mode" == "window" && "$(uname -s)" == Darwin ]]; then
    local id
    id=$("$WINDOW_ID_BIN" "$(basename "$APP")" 2>/dev/null || "$WINDOW_ID_BIN" "Arka Git" 2>/dev/null) || { echo "aviso: ventana no encontrada"; return 0; }
    screencapture -x -o -l"$id" "$file" || echo "aviso: no se pudo capturar $1"
    return 0
  fi
  case "$(uname -s)" in
    Darwin) screencapture -x "$file" ;;
    Linux) import -window root "$file" ;;
    MINGW*|MSYS*|CYGWIN*)
      powershell -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
        \$b=[System.Windows.Forms.SystemInformation]::VirtualScreen; \$bmp=New-Object System.Drawing.Bitmap \$b.Width,\$b.Height; \
        \$g=[System.Drawing.Graphics]::FromImage(\$bmp); \$g.CopyFromScreen(\$b.Left,\$b.Top,0,0,\$bmp.Size); \
        \$bmp.Save('$(cygpath -w "$file")')" ;;
  esac || echo "aviso: no se pudo capturar $1"
}

export ARKA_USER_DATA="$DATA" ARKA_SMOKE_DIR="$OUT"
if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* ]]; then
  export ARKA_USER_DATA="$(cygpath -w "$DATA")" ARKA_SMOKE_DIR="$(cygpath -w "$OUT")"
fi

"$APP" 2>&1 | while IFS= read -r line; do
  echo "$line"
  if [[ "$line" == ARKA_SMOKE_STEP* ]]; then shot "${line#ARKA_SMOKE_STEP }"; fi
done
status=${PIPESTATUS[0]}
echo "Informe:"; cat "$OUT/report.json" 2>/dev/null || echo "(sin informe)"
exit "$status"
