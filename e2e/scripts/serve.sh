#!/usr/bin/env bash
# F-54: arranca la UI (Leptos CSR) con Trunk para los E2E.
# Playwright espera a que `http://127.0.0.1:1420` responda; Trunk compila el WASM antes.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT/crates/arka-ui"

exec trunk serve \
  --address 127.0.0.1 \
  --port "${E2E_PORT:-1420}" \
  --no-autoreload
