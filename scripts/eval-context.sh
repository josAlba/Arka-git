#!/usr/bin/env bash
# F-21.32: banco de evaluación reproducible. En CI usa modo seco (sin claves).
set -euo pipefail
export PATH="${HOME}/.cargo/bin:${PATH}"
cd "$(dirname "$0")/.."
cargo run -q -p arka-core --example context_eval -- --json
