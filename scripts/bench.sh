#!/usr/bin/env bash
# Benchmarks reproducibles de Arka Git sobre repositorios grandes reales.
#
# Uso: scripts/bench.sh [carpeta-repos] [-- opciones de arka-bench]
#   carpeta-repos: dónde clonar (por defecto ../.bench-repos, fuera del repositorio).
#   BENCH_REPOS="git rust linux" elige qué repos clonar/medir (por defecto los tres).
#   KEEP_REPOS=1 conserva los clones al terminar (por defecto se borran). Los repositorios que ya
#   estaban en la carpeta se reutilizan y no se borran nunca.
#
# Clona (una vez) git/git completo y rust-lang/rust y torvalds/linux sin blobs
# (--filter=blob:none: historia completa, blobs solo del checkout), compila `arka-bench` con el
# perfil release de la app y escribe la tabla Markdown + JSON en docs/benchmarks/.
# Con `hyperfine` instalado, mide además la línea base de git con él (informativo).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="${1:-$ROOT/../.bench-repos}"
shift || true
[[ "${1:-}" == "--" ]] && shift
mkdir -p "$DIR"
DIR="$(cd "$DIR" && pwd)"
OUT="$ROOT/docs/benchmarks"
mkdir -p "$OUT"

# Sin arrays asociativos: el bash 3.2 de macOS no los tiene.
url_of() {
  case "$1" in
    git) echo "https://github.com/git/git.git" ;;
    rust) echo "https://github.com/rust-lang/rust.git" ;;
    linux) echo "https://github.com/torvalds/linux.git" ;;
    *) echo "repo desconocido: $1" >&2; exit 2 ;;
  esac
}

REPOS=()
CLONED=()
for name in ${BENCH_REPOS:-git rust linux}; do
  if [[ ! -d "$DIR/$name/.git" ]]; then
    echo "Clonando $name…"
    [[ -e "$DIR/$name" ]] || CLONED+=("$DIR/$name")
    if [[ "$name" == git ]]; then
      git clone -q "$(url_of "$name")" "$DIR/$name"
    else
      git clone -q --filter=blob:none "$(url_of "$name")" "$DIR/$name"
    fi
  fi
  # commit-graph actualizado: es lo que tendría un usuario tras `git maintenance`/`gc`.
  git -C "$DIR/$name" commit-graph write --reachable --changed-paths >/dev/null 2>&1 || true
  REPOS+=("$DIR/$name")
done

cargo build --release -p arka-bench
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/arka-bench"

STAMP="$(date +%Y-%m-%d)"
{
  echo "## Entorno ($STAMP)"
  echo
  echo "- SO: $(uname -srm)"
  if [[ -r /etc/os-release ]]; then echo "- Distribución: $(. /etc/os-release; echo "$PRETTY_NAME")"; fi
  if [[ "$(uname -s)" == Darwin ]]; then
    echo "- CPU: $(sysctl -n machdep.cpu.brand_string) ($(sysctl -n hw.ncpu) hilos)"
    echo "- RAM: $(( $(sysctl -n hw.memsize) / 1073741824 )) GiB"
  else
    echo "- CPU: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs) ($(nproc) hilos)"
    echo "- RAM: $(awk '/MemTotal/ {printf "%.0f GiB", $2/1048576}' /proc/meminfo)"
  fi
  echo "- $(git --version) · $(rustc --version)"
  echo "- Arka $(grep -m1 '^version' "$ROOT/Cargo.toml" | cut -d'"' -f2) ($(git -C "$ROOT" rev-parse --short HEAD))"
  echo
  for r in "${REPOS[@]}"; do
    echo "- $(basename "$r"): $(git -C "$r" rev-list --count --all) commits, $(git -C "$r" ls-files | wc -l) archivos, $(git -C "$r" for-each-ref | wc -l) refs, HEAD $(git -C "$r" rev-parse --short HEAD)"
  done
  echo
} | tee "$OUT/environment-$STAMP.md"

"$BIN" --json "$OUT/results-$STAMP.json" "$@" "${REPOS[@]}" | tee "$OUT/results-$STAMP.md"

if command -v hyperfine >/dev/null; then
  for r in "${REPOS[@]}"; do
    hyperfine --warmup 2 --export-markdown "$OUT/hyperfine-$(basename "$r")-$STAMP.md" \
      "git -C $r status --porcelain=v2 -z --branch --untracked-files=all" \
      "git -C $r log --topo-order --max-count=101 --branches --remotes --tags HEAD --format=%H" \
      "git -C $r for-each-ref refs/heads refs/remotes refs/tags"
  done
else
  echo "(hyperfine no está instalado: solo se usa la línea base interna de arka-bench)"
fi

if [[ "${KEEP_REPOS:-0}" != "1" ]]; then
  # `${a[@]+…}`: en el bash 3.2 de macOS una lista vacía falla con `set -u`.
  for r in ${CLONED[@]+"${CLONED[@]}"}; do rm -rf "$r"; done
fi
echo "Resultados en $OUT"
